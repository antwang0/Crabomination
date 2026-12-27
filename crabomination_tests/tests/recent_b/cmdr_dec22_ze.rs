//! `decks::cmdr_dec22_ze` — Commander cards of EDHREC ranks 28,281-29,300.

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

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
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

fn end_step(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield
        .iter()
        .filter(|c| c.is_token && c.controller == seat)
        .count()
}

fn cards(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

fn count(g: &GameState, id: CardId, kind: CounterType) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(kind)
}

fn combat(g: &mut GameState) {
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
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

#[test]
fn statics_switch_on() {
    let own = |def: fn() -> CardDefinition| {
        move |g: &mut GameState| {
            ready(g, 0, def());
        }
    };
    let bury = |defs: Vec<CardDefinition>| {
        move |g: &mut GameState| {
            for d in &defs {
                g.add_card_to_graveyard(0, d.clone());
            }
        }
    };
    let drew = |g: &mut GameState| g.players[0].cards_drawn_this_turn = 2;
    let shrunk = |g: &mut GameState| {
        let giant = ready(g, 1, catalog::hill_giant());
        g.battlefield_find_mut(giant)
            .unwrap()
            .add_counters(CounterType::MinusOneMinusOne, 1);
    };
    type On = Box<dyn Fn(&mut GameState)>;
    type Row = (CardDefinition, On, (i32, i32), (i32, i32), Vec<Keyword>);
    let table: Vec<Row> = vec![
        (
            catalog::sidewinder_naga(),
            Box::new(bury(vec![catalog::desert()])),
            (3, 2),
            (4, 2),
            vec![Keyword::Trample],
        ),
        (
            catalog::tenacious_hunter(),
            Box::new(shrunk),
            (4, 4),
            (4, 4),
            vec![Keyword::Vigilance, Keyword::Deathtouch],
        ),
        (
            catalog::renegade_firebrand(),
            Box::new(own(catalog::chandra_nalaar)),
            (3, 2),
            (4, 2),
            vec![Keyword::FirstStrike],
        ),
        (
            catalog::court_cleric(),
            Box::new(own(catalog::ajani_goldmane)),
            (1, 1),
            (2, 2),
            vec![],
        ),
        (
            catalog::abzan_kin_guard(),
            Box::new(own(catalog::black_knight)),
            (3, 3),
            (3, 3),
            vec![Keyword::Lifelink],
        ),
        (
            catalog::woolly_mammoths(),
            Box::new(own(catalog::snow_covered_forest)),
            (3, 2),
            (3, 2),
            vec![Keyword::Trample],
        ),
        (
            catalog::garrison_sergeant(),
            Box::new(own(catalog::boros_guildgate)),
            (3, 3),
            (3, 3),
            vec![Keyword::DoubleStrike],
        ),
        (
            catalog::bloodfire_enforcers(),
            Box::new(bury(vec![catalog::shock(), catalog::rampant_growth()])),
            (5, 2),
            (5, 2),
            vec![Keyword::FirstStrike, Keyword::Trample],
        ),
        (
            catalog::windwright_mage(),
            Box::new(bury(vec![catalog::sol_ring()])),
            (2, 2),
            (2, 2),
            vec![Keyword::Flying],
        ),
        (
            catalog::spinehorn_minotaur(),
            Box::new(drew),
            (2, 3),
            (2, 3),
            vec![Keyword::DoubleStrike],
        ),
        (
            catalog::trench_stalker(),
            Box::new(drew),
            (4, 5),
            (4, 5),
            vec![Keyword::Deathtouch, Keyword::Lifelink],
        ),
        (
            catalog::thraben_foulbloods(),
            Box::new(bury(vec![
                catalog::shock(),
                catalog::rampant_growth(),
                catalog::sol_ring(),
                catalog::island(),
            ])),
            (3, 2),
            (4, 3),
            vec![Keyword::Menace],
        ),
    ];
    for (def, on, before, after, keywords) in table {
        let (name, mut g) = (def.name, pod(2));
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), before, "{name}");
        assert!(keywords.iter().all(|k| !has(&g, id, k.clone())), "{name}");
        on(&mut g);
        assert_eq!(pt(&g, id), after, "{name}");
        assert!(keywords.iter().all(|k| has(&g, id, k.clone())), "{name}");
    }
    // Dapper Shieldmate stands taller on your turn alone.
    let mut g = pod(2);
    let mate = enters(&mut g, catalog::dapper_shieldmate());
    assert_eq!((pt(&g, mate), count(&g, mate, CounterType::Shield)), ((4, 2), 1));
    g.active_player_idx = 1;
    assert_eq!(pt(&g, mate), (2, 2));
}

#[test]
fn removal_reaches_what_it_names() {
    for (def, victim, spared) in [
        (catalog::defeat(), catalog::grizzly_bears(), Some(catalog::hill_giant())),
        (
            catalog::human_frailty(),
            catalog::elite_vanguard(),
            Some(catalog::grizzly_bears()),
        ),
        (
            catalog::molten_frame(),
            catalog::ornithopter(),
            Some(catalog::sol_ring()),
        ),
        (catalog::weigh_down(), catalog::hill_giant(), None),
        (catalog::synchronized_spellcraft(), catalog::air_elemental(), None),
        (catalog::public_execution(), catalog::air_elemental(), None),
        (
            catalog::mystic_melting(),
            catalog::sol_ring(),
            Some(catalog::grizzly_bears()),
        ),
    ] {
        let (name, mut g) = (def.name, pod(2));
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let id = ready(&mut g, 1, victim);
        if let Some(spared) = spared {
            let other = ready(&mut g, 1, spared);
            assert!(!legal(&g, def.clone(), other), "{name}");
        }
        let bystander = ready(&mut g, 1, catalog::hill_giant());
        cast(&mut g, def, &[perm(id)]);
        assert!(!on_board(&g, id) && on_board(&g, bystander), "{name}");
        assert_eq!(
            pt(&g, bystander),
            if name == "Public Execution" { (1, 3) } else { (3, 3) },
            "{name}"
        );
    }
    // Puncturing Blow exiles what it kills.
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::puncturing_blow(), &[perm(angel)]);
    assert!(g.exile.iter().any(|c| c.id == angel));
    // Induce Despair reads the card revealed.
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    hand(&mut g, 0, catalog::air_elemental());
    cast(&mut g, catalog::induce_despair(), &[perm(angel)]);
    assert!(!on_board(&g, angel), "-5/-5");
}

#[test]
fn bounces_and_tucks() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::temporal_machinations(), &[perm(bear)]);
    assert_eq!((cards(&g, 1), cards(&g, 0)), (1, 1), "and a card for the artifact");
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::forced_retreat(), &[perm(giant)]);
    assert_eq!(g.players[1].library[0].id, giant);
    let hound = ready(&mut g, 0, catalog::snow_hound());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(activate(&mut g, hound, 0, &[perm(elf)]));
    assert_eq!(cards(&g, 0), 3);
    let abolisher = ready(&mut g, 0, catalog::razorfin_abolisher());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g, abolisher, 0, &[perm(bear)]), "no counter");
    g.battlefield_find_mut(bear)
        .unwrap()
        .add_counters(CounterType::Charge, 1);
    assert!(activate(&mut g, abolisher, 0, &[perm(bear)]) && !on_board(&g, bear));
}

#[test]
fn counterspells_read_the_type() {
    for (def, stops) in [
        (catalog::extinguish(), [false, true, false]),
        (catalog::mystic_denial(), [true, true, false]),
        (catalog::halt_order(), [false, false, true]),
        (catalog::force_void(), [true, true, true]),
    ] {
        for (theirs, stopped) in [catalog::grizzly_bears(), catalog::mind_ravel(), catalog::sol_ring()]
            .into_iter()
            .zip(stops)
        {
            let mut g = pod(2);
            g.active_player_idx = 1;
            let sorcery = theirs.name == "Mind Ravel";
            let id = hand(&mut g, 1, theirs);
            for c in Color::ALL {
                g.players[1].mana_pool.add(c, 1);
            }
            g.priority.player_with_priority = 1;
            g.perform_action(GameAction::CastSpell {
                card_id: id,
                target: sorcery.then_some(Target::Player(0)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .unwrap();
            g.players[1].mana_pool = Default::default();
            assert_eq!(legal(&g, def.clone(), id), stopped, "{}", def.name);
            if stopped {
                cast(&mut g, def.clone(), &[perm(id)]);
                assert!(in_graveyard(&g, 1, id) && cards(&g, 0) == usize::from(def.name == "Halt Order"));
            }
        }
    }
}

#[test]
fn hand_and_library_spells() {
    let mut g = pod(2);
    for _ in 0..5 {
        hand(&mut g, 1, catalog::shock());
    }
    cast(&mut g, catalog::haunting_hymn(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 1, "four in your main phase");
    hand(&mut g, 1, catalog::shock());
    hand(&mut g, 1, catalog::shock());
    g.step = TurnStep::End;
    cast(&mut g, catalog::haunting_hymn(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 1, "two otherwise");
    // Tyrannize: the hand, or 7 life.
    for pay in [false, true] {
        let mut g = pod(2);
        hand(&mut g, 1, catalog::shock());
        script(&mut g, vec![DecisionAnswer::Bool(pay)]);
        cast(&mut g, catalog::tyrannize(), &[Target::Player(1)]);
        assert_eq!((cards(&g, 1), life(&g, 1)), if pay { (1, 13) } else { (0, 20) });
    }
    // Drastic Revelation: hand away, seven, three back at random.
    let mut g = pod(2);
    hand(&mut g, 0, catalog::shock());
    cast(&mut g, catalog::drastic_revelation(), &[]);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (4, 5));
    for (def, taken, binned) in [(catalog::beast_hunt(), 2, 1), (catalog::lair_delve(), 2, 0)] {
        let (name, mut g) = (def.name, pod(2));
        for d in [catalog::shock(), catalog::grizzly_bears(), catalog::grizzly_bears()] {
            let id = g.add_card_to_library(0, d);
            let at = g.players[0].library.iter().position(|c| c.id == id).unwrap();
            let card = g.players[0].library.remove(at);
            g.players[0].library.insert(0, card);
        }
        cast(&mut g, def, &[]);
        assert_eq!(cards(&g, 0), taken, "{name}");
        assert_eq!(g.players[0].graveyard.len(), 1 + binned, "{name}");
    }
}

#[test]
fn enters_abilities() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::black_knight());
    ready(&mut g, 1, catalog::hill_giant());
    for d in [catalog::hill_giant(), catalog::black_knight()] {
        ready(&mut g, 2, d);
    }
    enters(&mut g, catalog::kithkin_zealot());
    assert_eq!(life(&g, 0), 22, "one opponent's black and red permanents");

    let mut g = pod(2);
    let knight = g.add_card_to_graveyard(0, catalog::black_knight());
    enters(&mut g, catalog::barrow_witches());
    assert!(g.players[0].hand.iter().any(|c| c.id == knight));

    for artifacts in [2, 3] {
        let mut g = pod(2);
        for _ in 0..artifacts {
            ready(&mut g, 0, catalog::sol_ring());
        }
        enters(&mut g, catalog::bleak_coven_vampires());
        assert_eq!(life(&g, 1), if artifacts == 3 { 16 } else { 20 });
    }

    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::black_knight());
    let trainer = enters(&mut g, catalog::burning_yard_trainer());
    assert_eq!((pt(&g, mine), pt(&g, trainer)), ((4, 4), (3, 3)));
    assert!(has(&g, mine, Keyword::Trample) && has(&g, mine, Keyword::Haste));

    let mut g = pod(2);
    let card = g.add_card_to_graveyard(1, catalog::shock());
    enters(&mut g, catalog::disposal_mummy());
    assert!(g.exile.iter().any(|c| c.id == card));
    hand(&mut g, 1, catalog::shock());
    enters(&mut g, catalog::sanity_gnawers());
    hand(&mut g, 1, catalog::shock());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::ebon_dragon());
    assert_eq!(cards(&g, 1), 0);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::geistcatchers_rig());
    assert!(!on_board(&g, angel));
    enters(&mut g, catalog::sultai_skullkeeper());
    assert_eq!(g.players[0].graveyard.len(), 2);

    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    enters(&mut g, catalog::spire_patrol());
    g.active_player_idx = 1;
    g.do_untap();
    assert!(g.battlefield_find(giant).unwrap().tapped);

    let mut g = pod(2);
    script(&mut g, vec![DecisionAnswer::Mode(0)]);
    let ogre = enters(&mut g, catalog::defiant_ogre());
    assert_eq!(pt(&g, ogre), (4, 6));
    let tactician = enters(&mut g, catalog::aven_tactician());
    assert_eq!(p1p1(&g, tactician), 1, "bolster finds the least toughness");
}

#[test]
fn enters_only_if() {
    for on in [false, true] {
        let mut g = pod(2);
        if on {
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            destroy(&mut g, bear);
        }
        enters(&mut g, catalog::emissary_of_the_sleepless());
        assert_eq!(tokens(&g, 0), usize::from(on), "morbid");
        let prey = ready(&mut g, 1, catalog::grizzly_bears());
        enters(&mut g, catalog::vengeful_rebel());
        assert_eq!(on_board(&g, prey), !on, "revolt");
    }
}

#[test]
fn explorers_explore() {
    for def in [catalog::queens_agent(), catalog::emissary_of_sunrise()] {
        let mut g = pod(2);
        enters(&mut g, def);
        assert_eq!(cards(&g, 0), 1, "an Island off the top");
    }
}

#[test]
fn attack_abilities() {
    let mut g = pod(3);
    let spriggan = ready(&mut g, 0, catalog::hungry_spriggan());
    let citizen = ready(&mut g, 0, catalog::civil_servant());
    let friend = ready(&mut g, 0, catalog::civil_servant());
    attack(&mut g, spriggan, 1);
    assert_eq!(pt(&g, spriggan), (4, 4));
    g.attacking.clear();
    script(&mut g, vec![yes()]);
    attack(&mut g, citizen, 1);
    assert!(g.battlefield_find(friend).unwrap().tapped && has(&g, citizen, Keyword::Lifelink));
    assert_eq!(pt(&g, citizen), (3, 3));

    // Fiend Binder reaches the defending player's creature only.
    let mut g = pod(3);
    let (near, far) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 2, catalog::grizzly_bears()),
    );
    let binder = ready(&mut g, 0, catalog::fiend_binder());
    attack(&mut g, binder, 1);
    assert!(g.battlefield_find(near).unwrap().tapped && !g.battlefield_find(far).unwrap().tapped);

    let mut g = pod(2);
    let voice = enters(&mut g, catalog::voice_of_the_vermin());
    g.clear_sickness(voice);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, vec![DecisionAnswer::Target(perm(elf))]);
    attack(&mut g, voice, 1);
    assert_eq!(pt(&g, elf), (4, 4));

    for on in [false, true] {
        let mut g = pod(2);
        if on {
            g.add_card_to_graveyard(0, catalog::desert());
        }
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        let cerodon = ready(&mut g, 0, catalog::gilded_cerodon());
        attack(&mut g, cerodon, 1);
        assert_eq!(has(&g, wall, Keyword::CantBlock), on);
    }

    for on in [false, true] {
        let mut g = pod(2);
        if on {
            ready(&mut g, 0, catalog::vraska_the_unseen());
        }
        let raider = ready(&mut g, 0, catalog::vraskas_conquistador());
        attack(&mut g, raider, 1);
        assert_eq!(life(&g, 0), if on { 22 } else { 20 });
    }

    // Resplendent Griffin grows with the city's blessing: ten permanents.
    for lands in [8, 9] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::island());
        }
        let griffin = enters(&mut g, catalog::resplendent_griffin());
        g.clear_sickness(griffin);
        attack(&mut g, griffin, 1);
        assert_eq!(p1p1(&g, griffin), u32::from(lands == 9));
    }

    let mut g = pod(2);
    let cart = ready(&mut g, 0, catalog::runaway_carriage());
    attack(&mut g, cart, 1);
    assert!(on_board(&g, cart));
    combat(&mut g);
    assert!(in_graveyard(&g, 0, cart) && life(&g, 1) == 15);
}

#[test]
fn blocking_abilities() {
    let mut g = pod(2);
    let warrior = ready(&mut g, 0, catalog::deeproot_warrior());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    attack(&mut g, warrior, 1);
    assert!(block(&mut g, vec![(bear, warrior)]));
    assert_eq!(pt(&g, warrior), (3, 3));
    for (def, friend) in [
        (catalog::howlpack_wolf(), catalog::howlpack_wolf()),
        (catalog::marauding_boneslasher(), catalog::disposal_mummy()),
    ] {
        let mut g = pod(2);
        let blocker = ready(&mut g, 1, def);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        attack(&mut g, bear, 1);
        assert!(!block(&mut g, vec![(blocker, bear)]));
        ready(&mut g, 1, friend);
        assert!(block(&mut g, vec![(blocker, bear)]));
    }
    // Two blockers of different attackers fight.
    let mut g = pod(2);
    let (a, b) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    let (c, d) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker| Attack {
        attacker,
        target: AttackTarget::Player(1),
    };
    g.perform_action(GameAction::DeclareAttackers(vec![at(a), at(b)]))
        .unwrap();
    assert!(block(&mut g, vec![(c, a), (d, b)]));
    cast(&mut g, catalog::dissension_in_the_ranks(), &[perm(c), perm(d)]);
    assert!(!on_board(&g, c) && on_board(&g, d));
    // Vine Snare holds back only the small.
    let mut g = pod(3);
    let (small, big) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::runaway_carriage()),
    );
    cast(&mut g, catalog::vine_snare(), &[]);
    g.step = TurnStep::DeclareAttackers;
    let hits = vec![
        Attack {
            attacker: small,
            target: AttackTarget::Player(1),
        },
        Attack {
            attacker: big,
            target: AttackTarget::Player(2),
        },
    ];
    g.perform_action(GameAction::DeclareAttackers(hits)).unwrap();
    combat(&mut g);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 15));
}

#[test]
fn activated_abilities() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let effigy = ready(&mut g, 0, catalog::gnarled_effigy());
    assert!(activate(&mut g, effigy, 0, &[perm(giant)]));
    assert_eq!(pt(&g, giant), (2, 2));
    let doom = ready(&mut g, 0, catalog::errant_doomsayers());
    assert!(activate(&mut g, doom, 0, &[perm(giant)]));
    let caster = ready(&mut g, 0, catalog::dromoka_dunecaster());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(!activate(&mut g, caster, 0, &[perm(angel)]), "it flies");
    let fiends = ready(&mut g, 0, catalog::heckling_fiends());
    assert!(activate(&mut g, fiends, 0, &[perm(angel)]) && has(&g, angel, Keyword::MustAttack));

    // Outlets that may eat themselves.
    let mut g = pod(2);
    let outcast = ready(&mut g, 0, catalog::deranged_outcast());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, outcast, 0, &[perm(bear)]));
    assert_eq!((pt(&g, bear), on_board(&g, outcast)), ((4, 4), false));
    let blazer = ready(&mut g, 0, catalog::seething_pathblazer());
    let fuel = ready(&mut g, 0, catalog::air_elemental());
    assert!(activate(&mut g, blazer, 0, &[]));
    assert!(!on_board(&g, fuel) && pt(&g, blazer) == (4, 2) && has(&g, blazer, Keyword::FirstStrike));

    // One that may not, but takes any artifact.
    let mut g = pod(2);
    let hunter = ready(&mut g, 0, catalog::elite_headhunter());
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g, hunter, 0, &[perm(prey)]));
    ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, hunter, 0, &[perm(prey)]) && !on_board(&g, prey));

    let mut g = pod(2);
    let sage = ready(&mut g, 0, catalog::soldevi_sage());
    ready(&mut g, 0, catalog::island());
    assert!(!activate(&mut g, sage, 0, &[]));
    ready(&mut g, 0, catalog::island());
    assert!(activate(&mut g, sage, 0, &[]));
    assert_eq!(cards(&g, 0), 2);

    let mut g = pod(2);
    let diviner = ready(&mut g, 0, catalog::dune_diviner());
    assert!(!activate(&mut g, diviner, 0, &[]));
    ready(&mut g, 0, catalog::desert());
    assert!(activate(&mut g, diviner, 0, &[]) && life(&g, 0) == 21);

    let mut g = pod(2);
    let keeper = ready(&mut g, 0, catalog::keeper_of_the_cadence());
    let (bolt, bear) = (
        g.add_card_to_graveyard(1, catalog::shock()),
        g.add_card_to_graveyard(1, catalog::grizzly_bears()),
    );
    assert!(!activate(&mut g, keeper, 0, &[perm(bear)]) && activate(&mut g, keeper, 0, &[perm(bolt)]));
    assert_eq!(g.players[1].library.last().unwrap().id, bolt);
    let heretic = ready(&mut g, 0, catalog::thraben_heretic());
    assert!(activate(&mut g, heretic, 0, &[perm(bear)]) && g.exile.iter().any(|c| c.id == bear));

    let mut g = pod(2);
    let naga = ready(&mut g, 0, catalog::desiccated_naga());
    assert!(!activate(&mut g, naga, 0, &[Target::Player(1)]));
    ready(&mut g, 0, catalog::liliana_vess());
    assert!(activate(&mut g, naga, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));

    let mut g = pod(2);
    let moggie = enters(&mut g, catalog::stingmoggie());
    let land = ready(&mut g, 1, catalog::island());
    assert!(activate(&mut g, moggie, 0, &[perm(land)]));
    assert_eq!((on_board(&g, land), p1p1(&g, moggie)), (false, 1));
    let augur = ready(&mut g, 0, catalog::emberwilde_augur());
    assert!(!activate(&mut g, augur, 0, &[Target::Player(1)]));
    g.step = TurnStep::Upkeep;
    assert!(activate(&mut g, augur, 0, &[Target::Player(1)]) && life(&g, 1) == 17);

    // Fan Favorite is anyone's.
    let mut g = pod(3);
    let star = ready(&mut g, 0, catalog::fan_favorite());
    g.players[2].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 2;
    g.perform_action(GameAction::ActivateAbility {
        card_id: star,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("any player");
    drain_stack(&mut g);
    assert_eq!(pt(&g, star), (3, 3));

    let mut g = pod(2);
    let chaplain = g.add_card_to_graveyard(0, catalog::nearheath_chaplain());
    assert!(activate(&mut g, chaplain, 0, &[]));
    assert_eq!((tokens(&g, 0), g.exile.len()), (2, 1));
}

#[test]
fn soulbonds_share() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![yes()]);
    let guards = enters(&mut g, catalog::spectral_gateguards());
    assert!([bear, guards].iter().all(|&id| has(&g, id, Keyword::Vigilance)));
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::stonewright());
    assert!(activate(&mut g, bear, 0, &[]));
    assert_eq!(pt(&g, bear), (3, 2));
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![yes()]);
    enters(&mut g, catalog::stern_mentor());
    assert!(activate(&mut g, bear, 0, &[Target::Player(1)]));
    assert_eq!(g.players[1].graveyard.len(), 2);
}

#[test]
fn auras_and_upkeeps() {
    let mut g = pod(2);
    let (giant, white) = (
        ready(&mut g, 1, catalog::hill_giant()),
        ready(&mut g, 1, catalog::serra_angel()),
    );
    assert!(!legal(&g, catalog::encase_in_ice(), white));
    attach(&mut g, catalog::encase_in_ice(), giant);
    g.active_player_idx = 1;
    g.do_untap();
    assert!(g.battlefield_find(giant).unwrap().tapped);
    for def in [catalog::illusory_wrappings(), catalog::reduce_in_stature()] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::hill_giant());
        attach(&mut g, def, giant);
        assert_eq!(pt(&g, giant), (0, 2));
    }
    // The bill goes to whoever controls the enchanted permanent.
    for (aura, host) in [
        (catalog::soul_bleed(), catalog::hill_giant()),
        (catalog::feedback(), catalog::blind_obedience()),
    ] {
        let mut g = pod(3);
        let host = ready(&mut g, 1, host);
        attach(&mut g, aura, host);
        for seat in 0..3 {
            upkeep(&mut g, seat);
        }
        assert_eq!([life(&g, 0), life(&g, 1), life(&g, 2)], [20, 19, 20]);
    }
    let mut g = pod(2);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    attach(&mut g, catalog::fatal_attraction(), wall);
    assert_eq!(g.battlefield_find(wall).unwrap().damage, 2);
    upkeep(&mut g, 0);
    assert_eq!(g.battlefield_find(wall).unwrap().damage, 6);
    // Each Sliver bites its own controller.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::plague_sliver());
    ready(&mut g, 1, catalog::muscle_sliver());
    upkeep(&mut g, 1);
    upkeep(&mut g, 0);
    assert_eq!([life(&g, 0), life(&g, 1), life(&g, 2)], [19, 19, 20]);
}

#[test]
fn triggers_that_watch() {
    let mut g = pod(2);
    let fly = ready(&mut g, 0, catalog::giant_fly());
    let outcast = ready(&mut g, 0, catalog::deranged_outcast());
    assert!(activate(&mut g, outcast, 0, &[perm(fly)]));
    assert_eq!(pt(&g, fly), (5, 4), "+1/+0 and two counters");

    let mut g = pod(2);
    let gang = ready(&mut g, 0, catalog::gang_of_devils());
    let elves = [(); 3].map(|_| ready(&mut g, 1, catalog::llanowar_elves()));
    destroy(&mut g, gang);
    assert!(elves.iter().any(|&e| !on_board(&g, e)) || life(&g, 1) < 20);

    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::island());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    ready(&mut g, 0, catalog::nacre_talisman());
    script(&mut g, vec![yes()]);
    cast(&mut g, catalog::court_cleric(), &[]);
    assert!(!g.battlefield_find(ring).unwrap().tapped);

    for on in [false, true] {
        let mut g = pod(2);
        if on {
            ready(&mut g, 0, catalog::vraska_the_unseen());
        }
        let attendant = ready(&mut g, 0, catalog::attendant_of_vraska());
        g.battlefield_find_mut(attendant)
            .unwrap()
            .add_counters(CounterType::PlusOnePlusOne, 2);
        destroy(&mut g, attendant);
        assert_eq!(life(&g, 0), if on { 25 } else { 20 }, "its power as it last was");
    }

    let mut g = pod(2);
    let looter = ready(&mut g, 0, catalog::abomination_of_gudul());
    script(&mut g, vec![yes()]);
    attack(&mut g, looter, 1);
    combat(&mut g);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (0, 1));
}

#[test]
fn spells_that_pump_or_make() {
    let mut g = pod(2);
    let (mine, theirs) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    cast(&mut g, catalog::rookie_mistake(), &[perm(mine), perm(theirs)]);
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((2, 4), (1, 3)));
    cast(&mut g, catalog::cached_defenses(), &[]);
    assert_eq!(p1p1(&g, mine), 3);
    let mut g = pod(2);
    cast(&mut g, catalog::fierce_invocation(), &[]);
    let hidden = g.battlefield.iter().find(|c| c.face_down).unwrap().id;
    assert_eq!(pt(&g, hidden), (4, 4));
    let level = ready(&mut g, 0, catalog::null_champion());
    ready(&mut g, 0, catalog::time_of_heroes());
    let before = pt(&g, level);
    assert!(activate(&mut g, level, 0, &[]));
    assert_eq!(pt(&g, level), (6, 4), "from {before:?}: its first band and +2/+2");
    // Take Down: a flier hard, or every flier a little.
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bat = ready(&mut g, 1, catalog::suntail_hawk());
    for (mode, target) in [(1, None), (0, Some(perm(angel)))] {
        let id = hand(&mut g, 0, catalog::take_down());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpell {
            card_id: id,
            target,
            additional_targets: vec![],
            mode: Some(mode),
            x_value: None,
        };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
    }
    assert!(!on_board(&g, angel) && in_graveyard(&g, 1, bat));
    // Essence Filter: all, or all but the white.
    for mode in [0, 1] {
        let mut g = pod(2);
        let (w, u) = (
            ready(&mut g, 1, catalog::blind_obedience()),
            ready(&mut g, 1, catalog::propaganda()),
        );
        let id = hand(&mut g, 0, catalog::essence_filter());
        flood(&mut g, 0);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(mode as u32)]));
        let cast = GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        assert_eq!((on_board(&g, w), on_board(&g, u)), (mode == 1, false));
    }
    let mut g = pod(2);
    let goat = ready(&mut g, 1, catalog::mountain_goat());
    enters(&mut g, catalog::goatnapper());
    assert_eq!(g.computed_permanent(goat).unwrap().controller, 0);
    end_step(&mut g, 0);
}

#[test]
fn delayed_draws_come_next_upkeep() {
    for def in [catalog::mind_ravel(), catalog::touch_of_death()] {
        let mut g = pod(2);
        cast(&mut g, def, &[Target::Player(1)]);
        assert_eq!(cards(&g, 0), 0);
        g.turn_number += 1;
        upkeep(&mut g, 1);
        assert_eq!(cards(&g, 0), 1);
    }
}

#[test]
fn costs_and_keywords() {
    // Siren Reaver's raid discount.
    for raided in [false, true] {
        let mut g = pod(2);
        g.players[0].attacked_this_turn = raided;
        let id = hand(&mut g, 0, catalog::siren_reaver());
        g.players[0].mana_pool.add(Color::Blue, 3);
        let cast = GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.perform_action(cast).is_ok(), raided);
    }
    // Relentless Skaabs wants a creature card, and comes back once.
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::relentless_skaabs());
    flood(&mut g, 0);
    let cast = GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(cast.clone()).is_err());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    destroy(&mut g, id);
    assert_eq!((pt(&g, id), g.exile.len()), ((5, 5), 1));
    // Protection.
    let mut g = pod(2);
    let (cat, bramble) = (
        ready(&mut g, 1, catalog::nacatl_savage()),
        ready(&mut g, 1, catalog::grave_bramble()),
    );
    let effigy = ready(&mut g, 0, catalog::gnarled_effigy());
    assert!(!activate(&mut g, effigy, 0, &[perm(cat)]) && activate(&mut g, effigy, 0, &[perm(bramble)]));
}
