//! `decks::cmdr_dec22_zf` — Commander cards of EDHREC ranks 29,300-30,700.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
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
    let ev = g
        .resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx)
        .unwrap();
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
    g.battlefield_find(id)
        .unwrap()
        .counter_count(CounterType::PlusOnePlusOne)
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

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(seat),
    }]))
    .expect("attack");
    drain_stack(g);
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

fn upkeep(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
}

fn block(g: &mut GameState, pairs: Vec<(CardId, CardId)>) -> bool {
    let seat = g.battlefield_find(pairs[0].0).unwrap().controller;
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = seat;
    let ok = g.perform_action(GameAction::DeclareBlockers(pairs)).is_ok();
    drain_stack(g);
    ok
}

fn attach(g: &mut GameState, def: CardDefinition, host: CardId) -> CardId {
    cast(g, def, &[perm(host)])
}

fn delirium(g: &mut GameState, seat: usize) {
    for def in [
        catalog::grizzly_bears(),
        catalog::lightning_bolt(),
        catalog::island(),
        catalog::sol_ring(),
    ] {
        g.add_card_to_graveyard(seat, def);
    }
}

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

fn cards(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield
        .iter()
        .filter(|c| c.is_token && c.controller == seat)
        .count()
}

fn tap(g: &mut GameState, id: CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = true;
}

fn tapped(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).unwrap().tapped
}

/// Seat 0 may cast `def` at `target`.
fn legal(g: &GameState, def: CardDefinition, target: CardId) -> bool {
    let mut g = g.clone();
    let id = hand(&mut g, 0, def);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(perm(target)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .is_ok()
}

fn kick(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = hand(g, 0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    drain_stack(g);
    id
}

#[test]
fn removal_reads_its_filter() {
    for (def, victim, spared) in [
        (catalog::saltblast(), catalog::sol_ring(), catalog::serra_angel()),
        (
            catalog::reach_of_shadows(),
            catalog::serra_angel(),
            catalog::ornithopter(),
        ),
        (
            catalog::urgent_exorcism(),
            catalog::blind_obedience(),
            catalog::grizzly_bears(),
        ),
        (catalog::lava_flow(), catalog::island(), catalog::sol_ring()),
        (
            catalog::pinion_feast(),
            catalog::serra_angel(),
            catalog::grizzly_bears(),
        ),
        (catalog::reaver_ambush(), catalog::hill_giant(), catalog::serra_angel()),
    ] {
        let (name, mut g) = (def.name, pod(2));
        let (victim, spared) = (ready(&mut g, 1, victim), ready(&mut g, 1, spared));
        assert!(!legal(&g, def.clone(), spared), "{name}");
        cast(&mut g, def, &[perm(victim)]);
        assert!(!on_board(&g, victim) && on_board(&g, spared), "{name}");
    }
    // Rite of the Serpent pays for a +1/+1 counter.
    for grown in [0, 1] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear)
            .unwrap()
            .add_counters(CounterType::PlusOnePlusOne, grown);
        cast(&mut g, catalog::rite_of_the_serpent(), &[perm(bear)]);
        assert_eq!((on_board(&g, bear), tokens(&g, 0)), (false, grown as usize));
    }
    // Imperial Edict: the opponent picks, so hexproof is no help.
    let mut g = pod(3);
    let theirs = ready(&mut g, 1, catalog::slippery_bogle());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::imperial_edict(), &[Target::Player(1)]);
    assert!(!on_board(&g, theirs) && on_board(&g, mine));
    // Hazardous Conditions passes over anything with a counter.
    let mut g = pod(2);
    let (a, b) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    g.battlefield_find_mut(b).unwrap().add_counters(CounterType::Charge, 1);
    cast(&mut g, catalog::hazardous_conditions(), &[]);
    assert!(!on_board(&g, a) && pt(&g, b) == (2, 2));
}

#[test]
fn copies_in_the_graveyard_count() {
    let mut g = pod(2);
    for _ in 0..2 {
        g.add_card_to_graveyard(0, catalog::growth_cycle());
        g.add_card_to_graveyard(0, catalog::frantic_inventory());
        g.add_card_to_graveyard(0, catalog::galvanic_bombardment());
        g.add_card_to_graveyard(0, catalog::undead_servant());
    }
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::growth_cycle(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (9, 9));
    cast(&mut g, catalog::frantic_inventory(), &[]);
    assert_eq!(cards(&g, 0), 3);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    cast(&mut g, catalog::galvanic_bombardment(), &[perm(wall)]);
    assert_eq!(g.battlefield_find(wall).unwrap().damage, 4);
    enters(&mut g, catalog::undead_servant());
    assert_eq!(tokens(&g, 0), 2);
}

#[test]
fn pumps() {
    let mut g = pod(2);
    let (a, b) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    cast(&mut g, catalog::press_the_advantage(), &[perm(a), perm(b)]);
    assert!(
        [a, b]
            .iter()
            .all(|&id| pt(&g, id) == (4, 4) && has(&g, id, Keyword::Trample))
    );
    for (huatli, power) in [(false, 4), (true, 6)] {
        let mut g = pod(2);
        if huatli {
            ready(&mut g, 0, catalog::huatli_warrior_poet());
        }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::huatlis_spurring(), &[perm(bear)]);
        assert_eq!(pt(&g, bear), (power, 2));
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let scream = hand(&mut g, 0, catalog::bloodcurdling_scream());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: scream,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(3),
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (5, 2));
    // Dread Charge: only another black creature may block yours.
    let mut g = pod(2);
    let (dark, light) = (
        ready(&mut g, 0, catalog::black_knight()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    cast(&mut g, catalog::dread_charge(), &[]);
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker| Attack {
        attacker,
        target: AttackTarget::Player(1),
    };
    g.perform_action(GameAction::DeclareAttackers(vec![at(dark), at(light)]))
        .unwrap();
    assert!(!block(&mut g, vec![(wall, dark)]) && block(&mut g, vec![(wall, light)]));
}

#[test]
fn waterwhirl_and_shields() {
    let mut g = pod(2);
    let two = [
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::hill_giant()),
    ];
    cast(&mut g, catalog::waterwhirl(), &two.map(perm));
    assert_eq!(cards(&g, 1), 2);
    cast(&mut g, catalog::swift_maneuver(), &[Target::Player(0)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 19);
    let healer = ready(&mut g, 0, catalog::kithkin_healer());
    assert!(activate(&mut g, healer, 0, &[Target::Player(0)]));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 17);
    cast(&mut g, catalog::vampiric_touch(), &[Target::Player(1)]);
    assert_eq!((life(&g, 0), life(&g, 1)), (19, 18));
}

#[test]
fn statics_switch_on() {
    type On = fn(&mut GameState);
    type Row = (CardDefinition, On, (i32, i32), (i32, i32), Option<Keyword>);
    let table: Vec<Row> = vec![
        (
            catalog::hound_of_the_farbogs(),
            |g| delirium(g, 0),
            (5, 3),
            (5, 3),
            Some(Keyword::Menace),
        ),
        (
            catalog::guardian_of_the_great_conduit(),
            |g| {
                ready(g, 0, catalog::nissa_who_shakes_the_world());
            },
            (2, 4),
            (4, 4),
            Some(Keyword::Vigilance),
        ),
        (
            catalog::harbor_bandit(),
            |g| {
                ready(g, 0, catalog::island());
            },
            (2, 2),
            (3, 3),
            None,
        ),
        (
            catalog::ghalmas_warden(),
            |g| {
                (0..3).for_each(|_| {
                    ready(g, 0, catalog::sol_ring());
                })
            },
            (2, 4),
            (4, 6),
            None,
        ),
        (
            catalog::timberpack_wolf(),
            |g| {
                (0..2).for_each(|_| {
                    ready(g, 0, catalog::timberpack_wolf());
                })
            },
            (2, 2),
            (4, 4),
            None,
        ),
        (
            catalog::grim_strider(),
            |g| {
                (0..2).for_each(|_| {
                    hand(g, 0, catalog::shock());
                })
            },
            (6, 6),
            (4, 4),
            None,
        ),
        (
            catalog::prickleboar(),
            |g| g.active_player_idx = 0,
            (3, 3),
            (5, 3),
            Some(Keyword::FirstStrike),
        ),
    ];
    for (def, on, before, after, k) in table {
        let (name, mut g) = (def.name, pod(2));
        g.active_player_idx = 1;
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), before, "{name}");
        on(&mut g);
        assert_eq!(pt(&g, id), after, "{name}");
        assert!(k.is_none_or(|k| has(&g, id, k)), "{name}");
    }
    let mut g = pod(2);
    let (mine, theirs) = (
        ready(&mut g, 0, catalog::hill_giant()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    ready(&mut g, 0, catalog::vibrating_sphere());
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((5, 3), (3, 3)));
    g.active_player_idx = 1;
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((3, 1), (3, 3)));
}

#[test]
fn auras() {
    let mut g = pod(2);
    let (up, down) = (
        ready(&mut g, 1, catalog::hill_giant()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    tap(&mut g, down);
    for def in [catalog::entangling_vines(), catalog::glimmerdust_nap()] {
        assert!(!legal(&g, def.clone(), up) && legal(&g, def, down));
    }
    attach(&mut g, catalog::entangling_vines(), down);
    let fist = ready(&mut g, 1, catalog::grizzly_bears());
    attach(&mut g, catalog::leaden_fists(), fist);
    assert_eq!(pt(&g, fist), (5, 5));
    let snared = ready(&mut g, 1, catalog::grizzly_bears());
    attach(&mut g, catalog::eternity_snare(), snared);
    assert_eq!(cards(&g, 0), 1);
    [fist, snared, up].iter().for_each(|&id| tap(&mut g, id));
    g.active_player_idx = 1;
    g.do_untap();
    assert_eq!(
        [down, fist, snared, up].map(|id| tapped(&g, id)),
        [true, true, true, false]
    );
    g.active_player_idx = 0;
    let angel = ready(&mut g, 1, catalog::serra_angel());
    attach(&mut g, catalog::grounded(), angel);
    assert!(!has(&g, angel, Keyword::Flying) && has(&g, angel, Keyword::Vigilance));
    attach(&mut g, catalog::mists_of_littjara(), angel);
    assert_eq!(pt(&g, angel), (1, 4));
    attach(&mut g, catalog::krovikan_fetish(), angel);
    assert_eq!((pt(&g, angel), cards(&g, 0)), ((2, 5), 1));
    g.turn_number += 1;
    upkeep(&mut g, 1);
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn enters_abilities() {
    for on in [false, true] {
        let mut g = pod(2);
        g.players[0].attacked_this_turn = on;
        if on {
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            destroy(&mut g, bear);
            ready(&mut g, 0, catalog::llanowar_elves());
        }
        enters(&mut g, catalog::hollowhenge_scavenger());
        assert_eq!(life(&g, 0), if on { 25 } else { 20 }, "morbid");
        enters(&mut g, catalog::bellowing_saddlebrute());
        assert_eq!(life(&g, 0), if on { 25 } else { 16 }, "raid");
        let before = cards(&g, 0);
        enters(&mut g, catalog::rhox_meditant());
        assert_eq!(cards(&g, 0) - before, 1, "the Scavenger is green");
    }
    let mut g = pod(2);
    let scavenger = enters(&mut g, catalog::sandsteppe_scavenger());
    assert_eq!(p1p1(&g, scavenger), 2);
    let mage = enters(&mut g, catalog::sandcrafter_mage());
    assert_eq!(p1p1(&g, mage), 1);
    let mut g = pod(2);
    enters(&mut g, catalog::ornery_kudu());
    let kudu = g.battlefield.last().unwrap().id;
    assert_eq!(pt(&g, kudu), (2, 3));

    let mut g = pod(2);
    let (land, a, b) = (
        ready(&mut g, 1, catalog::island()),
        ready(&mut g, 1, catalog::hill_giant()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    enters(&mut g, catalog::intrusive_packbeast());
    assert!(tapped(&g, a) && tapped(&g, b));
    enters(&mut g, catalog::stensia_innkeeper());
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, land) && !tapped(&g, a));

    let mut g = pod(2);
    let lands = [(); 3].map(|_| ready(&mut g, 0, catalog::island()));
    enters(&mut g, catalog::sea_drake());
    assert_eq!(lands.iter().filter(|&&l| on_board(&g, l)).count(), 1);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let crasher = enters(&mut g, catalog::yaroks_wavecrasher());
    assert!(on_board(&g, crasher), "\"another creature\"");
    assert_eq!(cards(&g, 0), 3, "{}", on_board(&g, elf));

    let mut g = pod(2);
    let trial = enters(&mut g, catalog::trial_of_zeal());
    assert!(on_board(&g, trial));
    let host = ready(&mut g, 0, catalog::hill_giant());
    attach(&mut g, catalog::cartouche_of_zeal(), host);
    assert!(g.players[0].hand.iter().any(|c| c.id == trial));

    for paid in [false, true] {
        let mut g = pod(3);
        let ring = ready(&mut g, 0, catalog::sol_ring());
        script(&mut g, vec![DecisionAnswer::Bool(paid)]);
        let rebel = enters(&mut g, catalog::ironclad_revolutionary());
        assert_eq!((on_board(&g, ring), p1p1(&g, rebel)), (!paid, if paid { 2 } else { 0 }));
        assert_eq!([life(&g, 1), life(&g, 2)], if paid { [18, 18] } else { [20, 20] });
    }
}

#[test]
fn kicked_or_not() {
    let mut g = pod(2);
    let plain = enters(&mut g, catalog::shalais_acolyte());
    let kicked = kick(&mut g, catalog::shalais_acolyte());
    assert_eq!((pt(&g, plain), pt(&g, kicked)), ((3, 4), (5, 6)));
    let (slow, fast) = (
        enters(&mut g, catalog::scorch_rider()),
        kick(&mut g, catalog::scorch_rider()),
    );
    assert!(!has(&g, slow, Keyword::Haste) && has(&g, fast, Keyword::Haste));
    let count = |g: &GameState| {
        g.battlefield
            .iter()
            .map(|c| c.counter_count(CounterType::PlusOnePlusOne))
            .sum::<u32>()
    };
    enters(&mut g, catalog::juniper_order_rootweaver());
    assert_eq!(count(&g), 2);
    kick(&mut g, catalog::juniper_order_rootweaver());
    assert_eq!(count(&g), 3);
}

#[test]
fn attack_abilities() {
    for on in [false, true] {
        let mut g = pod(2);
        if on {
            ready(&mut g, 0, catalog::sol_ring());
            ready(&mut g, 0, catalog::colossal_dreadmaw());
        }
        let pilgrim = ready(&mut g, 0, catalog::stone_haven_pilgrim());
        let knight = ready(&mut g, 0, catalog::tilonallis_knight());
        g.step = TurnStep::DeclareAttackers;
        let at = |attacker| Attack {
            attacker,
            target: AttackTarget::Player(1),
        };
        g.perform_action(GameAction::DeclareAttackers(vec![at(pilgrim), at(knight)]))
            .unwrap();
        drain_stack(&mut g);
        let size = if on { (3, 3) } else { (2, 2) };
        assert_eq!((pt(&g, pilgrim), pt(&g, knight)), (size, size));
        assert_eq!(has(&g, pilgrim, Keyword::Lifelink), on);
    }
    for def in [catalog::trained_condor(), catalog::heavenly_qilin()] {
        let mut g = pod(2);
        let (bird, bear) = (ready(&mut g, 0, def), ready(&mut g, 0, catalog::grizzly_bears()));
        attack(&mut g, bird, 1);
        assert!(has(&g, bear, Keyword::Flying));
    }
    let mut g = pod(2);
    let cathar = ready(&mut g, 0, catalog::steadfast_cathar());
    attack(&mut g, cathar, 1);
    assert_eq!(pt(&g, cathar), (2, 3));
    let mut g = pod(2);
    let (skaab, bear) = (
        ready(&mut g, 0, catalog::havengul_skaab()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    attack(&mut g, skaab, 1);
    assert!(!on_board(&g, bear) && on_board(&g, skaab));
    let mut g = pod(2);
    let (ogre, bear) = (
        ready(&mut g, 0, catalog::brawl_bash_ogre()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    script(&mut g, vec![yes()]);
    attack(&mut g, ogre, 1);
    assert_eq!((pt(&g, ogre), on_board(&g, bear)), ((5, 5), false));
}

#[test]
fn blocking() {
    let mut g = pod(2);
    let warrior = ready(&mut g, 0, catalog::norwood_warrior());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    attack(&mut g, warrior, 1);
    assert!(block(&mut g, vec![(elf, warrior)]) && pt(&g, warrior) == (3, 3));
    // Kolaghan Aspirant burns each blocker (CR 509.3d).
    let mut g = pod(2);
    let aspirant = ready(&mut g, 0, catalog::kolaghan_aspirant());
    let elves = [(); 2].map(|_| ready(&mut g, 1, catalog::llanowar_elves()));
    attack(&mut g, aspirant, 1);
    assert!(block(&mut g, elves.iter().map(|&e| (e, aspirant)).collect()));
    assert!(elves.iter().all(|&e| !on_board(&g, e)));
    for (attacker, stopped, able) in [
        (
            catalog::audacious_infiltrator(),
            catalog::ornithopter(),
            catalog::grizzly_bears(),
        ),
        (catalog::fen_hauler(), catalog::ornithopter(), catalog::grizzly_bears()),
        (
            catalog::noggle_bandit(),
            catalog::grizzly_bears(),
            catalog::wall_of_stone(),
        ),
        (
            catalog::elite_vanguard(),
            catalog::hunted_ghoul(),
            catalog::grizzly_bears(),
        ),
    ] {
        let (name, mut g) = (attacker.name, pod(2));
        let id = ready(&mut g, 0, attacker);
        let (stopped, able) = (ready(&mut g, 1, stopped), ready(&mut g, 1, able));
        attack(&mut g, id, 1);
        assert!(
            !block(&mut g, vec![(stopped, id)]) && block(&mut g, vec![(able, id)]),
            "{name}"
        );
    }
    // Fire at Will: attackers and blockers only.
    let mut g = pod(2);
    let (bear, idle) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    );
    attack(&mut g, bear, 1);
    assert!(!legal(&g, catalog::fire_at_will(), idle) && legal(&g, catalog::fire_at_will(), bear));
    let (dagger, shield) = (
        ready(&mut g, 0, catalog::kithkin_daggerdare()),
        ready(&mut g, 0, catalog::kithkin_shielddare()),
    );
    assert!(!activate(&mut g, shield, 0, &[perm(bear)]) && activate(&mut g, dagger, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (4, 4));
    // Warning fogs one attacker.
    cast(&mut g, catalog::warning(), &[perm(bear)]);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn attack_limits() {
    for on in [false, true] {
        let mut g = pod(2);
        let galleon = ready(&mut g, 0, catalog::armored_galleon());
        let cyclops = ready(&mut g, 0, catalog::piston_fist_cyclops());
        if on {
            ready(&mut g, 1, catalog::island());
            cast(&mut g, catalog::frantic_inventory(), &[]);
        }
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        for id in [galleon, cyclops] {
            let at = vec![Attack {
                attacker: id,
                target: AttackTarget::Player(1),
            }];
            assert_eq!(g.clone().perform_action(GameAction::DeclareAttackers(at)).is_ok(), on);
        }
    }
    let mut g = pod(2);
    let isle = ready(&mut g, 0, catalog::island());
    let serpent = ready(&mut g, 0, catalog::slipstream_serpent());
    destroy(&mut g, isle);
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(!on_board(&g, serpent));
}

#[test]
fn deaths() {
    let mut g = pod(2);
    let grinner = ready(&mut g, 0, catalog::gristle_grinner());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    destroy(&mut g, elf);
    assert_eq!(pt(&g, grinner), (5, 5));
    let (thrash, buried) = (
        ready(&mut g, 0, catalog::carrion_thrash()),
        g.add_card_to_graveyard(0, catalog::hill_giant()),
    );
    flood(&mut g, 0);
    script(&mut g, vec![yes()]);
    destroy(&mut g, thrash);
    assert!(
        g.players[0].hand.iter().any(|c| c.id == buried),
        "another creature card"
    );
    let mut g = pod(2);
    let (executioner, bear) = (
        ready(&mut g, 0, catalog::undead_executioner()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    );
    script(&mut g, vec![yes()]);
    destroy(&mut g, executioner);
    assert!(!on_board(&g, bear));
    // Midnight Entourage: each Aetherborn, itself included.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::midnight_entourage());
    let guest = ready(&mut g, 0, catalog::ironclad_revolutionary());
    assert_eq!((pt(&g, host), pt(&g, guest)), ((3, 3), (5, 5)));
    destroy(&mut g, guest);
    destroy(&mut g, host);
    assert_eq!((cards(&g, 0), life(&g, 0)), (2, 18));
    // Mausoleum Harpy waits for the city's blessing.
    for lands in [7, 8] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::island());
        }
        let elf = ready(&mut g, 0, catalog::llanowar_elves());
        let harpy = enters(&mut g, catalog::mausoleum_harpy());
        destroy(&mut g, elf);
        assert_eq!(p1p1(&g, harpy), u32::from(lands == 8));
    }
    // Silumgar Butcher's exploit.
    let mut g = pod(2);
    let (fodder, giant) = (
        ready(&mut g, 0, catalog::llanowar_elves()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    script(
        &mut g,
        vec![
            yes(),
            DecisionAnswer::Cards(vec![fodder]),
            DecisionAnswer::Target(perm(giant)),
        ],
    );
    enters(&mut g, catalog::silumgar_butcher());
    assert!(!on_board(&g, fodder) && !on_board(&g, giant));
}

#[test]
fn spell_and_discard_watchers() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::nurturer_initiate());
    ready(&mut g, 0, catalog::smolder_initiate());
    script(&mut g, vec![yes(), yes()]);
    cast(&mut g, catalog::llanowar_elves(), &[]);
    assert_eq!(
        g.battlefield
            .iter()
            .filter_map(|c| g.computed_permanent(c.id))
            .map(|c| c.power)
            .sum::<i32>(),
        4
    );
    assert!(on_board(&g, elf) && life(&g, 1) == 20);
    let mut g = pod(2);
    let (guard, ring) = (
        ready(&mut g, 0, catalog::hekma_sentinels()),
        ready(&mut g, 0, catalog::ring_of_renewal()),
    );
    hand(&mut g, 0, catalog::shock());
    assert!(activate(&mut g, ring, 0, &[]));
    assert_eq!((cards(&g, 0), pt(&g, guard)), (2, (3, 4)));
    let mut g = pod(2);
    let tracker = ready(&mut g, 0, catalog::godtracker_of_jund());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::grizzly_bears());
    enters(&mut g, catalog::fen_hauler());
    assert_eq!(p1p1(&g, tracker), 1, "power 5 or more");
    let mut g = pod(2);
    let ghost = ready(&mut g, 0, catalog::gossamer_phantasm());
    cast(&mut g, catalog::growth_cycle(), &[perm(ghost)]);
    assert!(!on_board(&g, ghost));
    // Freyalise's Charm hears an opponent's black spell, and goes home.
    let mut g = pod(2);
    let charm = ready(&mut g, 0, catalog::freyalises_charm());
    flood(&mut g, 0);
    script(&mut g, vec![yes()]);
    let knight = hand(&mut g, 1, catalog::black_knight());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastSpell {
        card_id: knight,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);
    assert!(activate(&mut g, charm, 0, &[]) && cards(&g, 0) == 2);
}

#[test]
fn activated_abilities() {
    // (card, a legal target for its first ability, what it needs, whether the target survives)
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let cutter = ready(&mut g, 0, catalog::goblin_skycutter());
    assert!(!activate(&mut g, cutter, 0, &[perm(bear)]) && activate(&mut g, cutter, 0, &[perm(angel)]));
    assert!(!has(&g, angel, Keyword::Flying) && g.battlefield_find(angel).unwrap().damage == 2);
    let breaker = ready(&mut g, 0, catalog::ogre_siegebreaker());
    assert!(!activate(&mut g, breaker, 0, &[perm(bear)]) && activate(&mut g, breaker, 0, &[perm(angel)]));
    assert!(!on_board(&g, angel));
    let team = ready(&mut g, 0, catalog::dwarven_demolition_team());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(!activate(&mut g, team, 0, &[perm(bear)]) && activate(&mut g, team, 0, &[perm(wall)]));
    let slayer = ready(&mut g, 0, catalog::undead_slayer());
    let ghoul = ready(&mut g, 1, catalog::hunted_ghoul());
    assert!(!activate(&mut g, slayer, 0, &[perm(bear)]) && activate(&mut g, slayer, 0, &[perm(ghoul)]));
    let arsonists = ready(&mut g, 0, catalog::boggart_arsonists());
    let plains = ready(&mut g, 1, catalog::plains());
    assert!(!activate(&mut g, arsonists, 0, &[perm(bear)]) && activate(&mut g, arsonists, 0, &[perm(plains)]));
    let enforcer = ready(&mut g, 0, catalog::celestial_enforcer());
    assert!(!activate(&mut g, enforcer, 0, &[perm(bear)]));
    ready(&mut g, 0, catalog::storm_crow());
    assert!(activate(&mut g, enforcer, 0, &[perm(bear)]) && tapped(&g, bear));
    let cathar = ready(&mut g, 0, catalog::veteran_cathar());
    assert!(activate(&mut g, cathar, 0, &[perm(cathar)]) && has(&g, cathar, Keyword::DoubleStrike));
    let aegis = ready(&mut g, 0, catalog::aegis_of_the_meek());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(!activate(&mut g, aegis, 0, &[perm(bear)]) && activate(&mut g, aegis, 0, &[perm(elf)]));
    assert_eq!(pt(&g, elf), (2, 3));

    let mut g = pod(2);
    let (mine, theirs) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    );
    let pride = ready(&mut g, 0, catalog::nacatl_hunt_pride());
    assert!(activate(&mut g, pride, 0, &[perm(theirs)]) && has(&g, theirs, Keyword::CantBlock));
    let invoker = ready(&mut g, 0, catalog::banes_invoker());
    assert!(activate(&mut g, invoker, 0, &[perm(mine), perm(invoker)]));
    assert!(
        [mine, invoker]
            .iter()
            .all(|&id| pt(&g, id) == (4, 4) && has(&g, id, Keyword::Flying))
    );
    let ascent = ready(&mut g, 0, catalog::arnjlots_ascent());
    assert!(activate(&mut g, ascent, 0, &[perm(pride)]) && has(&g, pride, Keyword::Flying));
    let quarter = enters(&mut g, catalog::salt_road_quartermasters());
    assert!(activate(&mut g, quarter, 0, &[perm(pride)]));
    assert_eq!((p1p1(&g, quarter), p1p1(&g, pride)), (1, 1));
    let dog = ready(&mut g, 0, catalog::pack_mastiff());
    let pup = ready(&mut g, 0, catalog::pack_mastiff());
    assert!(activate(&mut g, dog, 0, &[]));
    assert_eq!((pt(&g, dog), pt(&g, pup)), ((3, 2), (3, 2)));
    let sentinel = ready(&mut g, 0, catalog::drudge_sentinel());
    assert!(activate(&mut g, sentinel, 0, &[]));
    assert!(tapped(&g, sentinel) && has(&g, sentinel, Keyword::Indestructible));
    let horn = ready(&mut g, 0, catalog::revelsong_horn());
    assert!(activate(&mut g, horn, 0, &[perm(sentinel)]) && pt(&g, sentinel) == (3, 2));
    let censer = enters(&mut g, catalog::necrogen_censer());
    assert!(activate(&mut g, censer, 0, &[Target::Player(1)]) && life(&g, 1) == 18);

    // Costs paid from hand.
    let mut g = pod(2);
    let trooper = ready(&mut g, 0, catalog::erstwhile_trooper());
    hand(&mut g, 0, catalog::shock());
    assert!(!activate(&mut g, trooper, 0, &[]), "not a creature card");
    hand(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, trooper, 0, &[]) && pt(&g, trooper) == (4, 4));
    assert!(!activate(&mut g, trooper, 0, &[]), "once each turn");
    let trance = ready(&mut g, 0, catalog::mesmeric_trance());
    assert!(activate(&mut g, trance, 0, &[]) && cards(&g, 0) == 2);
    let sentinel = ready(&mut g, 0, catalog::tolarian_sentinel());
    assert!(activate(&mut g, sentinel, 0, &[perm(trance)]) && !on_board(&g, trance));

    let mut g = pod(2);
    let creeper = g.add_card_to_graveyard(0, catalog::jungle_creeper());
    assert!(activate(&mut g, creeper, 0, &[]) && g.players[0].hand.iter().any(|c| c.id == creeper));
    let trial = ready(&mut g, 0, catalog::companion_of_the_trials());
    tap(&mut g, trial);
    assert!(!activate(&mut g, trial, 0, &[perm(trial)]));
    ready(&mut g, 0, catalog::gideon_jura());
    assert!(activate(&mut g, trial, 0, &[perm(trial)]) && !tapped(&g, trial));
}

#[test]
fn casting_rules() {
    let mut g = pod(2);
    let retainers = hand(&mut g, 0, catalog::hewed_stone_retainers());
    flood(&mut g, 0);
    let cast_it = GameAction::CastSpell {
        card_id: retainers,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(cast_it.clone()).is_err());
    cast(&mut g, catalog::reap_the_seagraf(), &[]);
    assert_eq!(tokens(&g, 0), 1);
    g.perform_action(cast_it).expect("a second spell");
    drain_stack(&mut g);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let skaab = enters(&mut g, catalog::headless_skaab());
    assert!(tapped(&g, skaab));
}

/// CR 702.37e — turned up, the Efreet pings, with its megamorph counter.
#[test]
fn atarka_efreet_pings_as_it_turns_up() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::atarka_efreet());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: id })
        .expect("face down");
    drain_stack(&mut g);
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(1))]);
    flood(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUp { card_id: id })
        .expect("face up");
    drain_stack(&mut g);
    assert_eq!((pt(&g, id), life(&g, 1)), ((6, 2), 19));
}

#[test]
fn diregraf_escort_shares_protection() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::diregraf_escort());
    assert!(has(
        &g,
        bear,
        Keyword::ProtectionFromCreatureType(crabomination::card::CreatureType::Zombie)
    ));
}

#[test]
fn clash_and_boast() {
    let mut g = pod(2);
    let mob = ready(&mut g, 0, catalog::hagi_mob());
    assert!(!activate(&mut g, mob, 0, &[Target::Player(1)]), "it hasn't attacked");
    attack(&mut g, mob, 1);
    assert!(activate(&mut g, mob, 0, &[Target::Player(1)]) && life(&g, 1) == 19);
    // Springjack Knight wins a clash with the costlier card on top.
    let mut g = pod(2);
    let top = hand(&mut g, 0, catalog::serra_angel());
    let card = g.players[0].remove_from_hand(top).unwrap();
    g.players[0].library.insert(0, card);
    let knight = ready(&mut g, 0, catalog::springjack_knight());
    attack(&mut g, knight, 1);
    assert!(has(&g, knight, Keyword::DoubleStrike));
}
