//! `decks::cmdr_dec22_zd` — Commander cards of EDHREC ranks 24,599-28,300.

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

fn soldiers(g: &GameState, seat: usize) -> usize {
    g.battlefield
        .iter()
        .filter(|c| c.is_token && c.controller == seat)
        .count()
}

/// Five mana values in seat 0's graveyard.
fn five_values(g: &mut GameState) {
    for def in [
        catalog::island(),
        catalog::lightning_bolt(),
        catalog::grizzly_bears(),
        catalog::hill_giant(),
        catalog::air_elemental(),
    ] {
        g.add_card_to_graveyard(0, def);
    }
}

#[test]
fn pumps_until_end_of_turn() {
    for (def, want, k) in [
        (catalog::rally_maneuver(), (4, 2), Some(Keyword::FirstStrike)),
        (catalog::monstrous_step(), (9, 9), None),
        (catalog::synchronized_strike(), (4, 4), None),
        (catalog::lightning_blow(), (2, 2), Some(Keyword::FirstStrike)),
        (catalog::shed_weakness(), (4, 4), None),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, def, &[perm(bear)]);
        assert_eq!(pt(&g, bear), want, "{name}");
        assert!(k.is_none_or(|k| has(&g, bear, k)), "{name}");
    }
    let mut g = pod(2);
    let (a, b) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    cast(&mut g, catalog::rally_maneuver(), &[perm(a), perm(b)]);
    assert_eq!((pt(&g, b), has(&g, b, Keyword::Lifelink)), ((2, 4), true));
    // Shed Weakness takes a -1/-1 counter off, if its caster wants.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear)
        .unwrap()
        .add_counters(CounterType::MinusOneMinusOne, 1);
    script(&mut g, vec![yes()]);
    cast(&mut g, catalog::shed_weakness(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (4, 4));
}

#[test]
fn removal_reaches_its_target() {
    for (def, victim) in [
        (catalog::whack(), catalog::air_elemental()),
        (catalog::spreading_flames(), catalog::air_elemental()),
        (catalog::searing_barb(), catalog::grizzly_bears()),
        (catalog::furious_reprisal(), catalog::grizzly_bears()),
        (catalog::release_the_ants(), catalog::llanowar_elves()),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim);
        let mut targets = vec![perm(id)];
        if name == "Furious Reprisal" {
            targets.push(Target::Player(1));
        }
        cast(&mut g, def, &targets);
        assert!(!on_board(&g, id), "{name}");
        assert_eq!(life(&g, 1), if name == "Furious Reprisal" { 18 } else { 20 }, "{name}");
        // Searing Barb incubates.
        assert_eq!(soldiers(&g, 0), usize::from(name == "Searing Barb"), "{name}");
    }
}

#[test]
fn whack_is_cheap_against_white() {
    for (victim, castable) in [(catalog::serra_angel(), true), (catalog::hill_giant(), false)] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim);
        let whack = hand(&mut g, 0, catalog::whack());
        g.players[0].mana_pool.add(Color::Black, 1);
        let cast = GameAction::CastSpell {
            card_id: whack,
            target: Some(perm(id)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.perform_action(cast).is_ok(), castable);
    }
}

#[test]
fn dark_temper_destroys_for_a_black_permanent() {
    for black in [false, true] {
        let mut g = pod(2);
        if black {
            ready(&mut g, 0, catalog::black_knight());
        }
        let id = ready(&mut g, 1, catalog::air_elemental());
        cast(&mut g, catalog::dark_temper(), &[perm(id)]);
        assert_eq!(on_board(&g, id), !black);
    }
}

#[test]
fn creatures_hit_each_other() {
    let mut g = pod(2);
    let (a, b) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::hill_giant()),
    );
    let angel = ready(&mut g, 1, catalog::air_elemental());
    cast(&mut g, catalog::combo_attack(), &[perm(a), perm(b), perm(angel)]);
    assert!(!on_board(&g, angel) && on_board(&g, a), "2 + 3 to a 4/4, nothing back");
    // Rivals' Duel: two that share no creature type.
    let (c, d) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::llanowar_elves()),
    );
    let duel = hand(&mut g, 0, catalog::rivals_duel());
    flood(&mut g, 0);
    let duel_at = |x, y| GameAction::CastSpell {
        card_id: duel,
        target: Some(perm(x)),
        additional_targets: vec![perm(y)],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(duel_at(a, c)).is_err(), "two Bears");
    g.perform_action(duel_at(c, d)).expect("a Bear and an Elf");
    drain_stack(&mut g);
    assert!(!on_board(&g, d) && on_board(&g, c));
}

#[test]
fn escalated_modes_are_one_or_both() {
    let mut g = pod(2);
    let (mine, theirs) = (
        ready(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::llanowar_elves()),
    );
    let spell = hand(&mut g, 0, catalog::borrowed_malevolence());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: spell,
        spree_modes: vec![0, 1],
        target: Some(perm(mine)),
        additional_targets: vec![perm(theirs)],
        x_value: None,
    })
    .expect("both");
    drain_stack(&mut g);
    assert_eq!((pt(&g, mine), on_board(&g, theirs)), ((3, 3), false));
    let grace = hand(&mut g, 0, catalog::borrowed_grace());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: grace,
        spree_modes: vec![0, 1],
        target: None,
        additional_targets: vec![],
        x_value: None,
    })
    .expect("both");
    drain_stack(&mut g);
    assert_eq!(pt(&g, mine), (5, 5));
}

#[test]
fn hand_attack() {
    let mut g = pod(3);
    let (land, bolt) = (
        hand(&mut g, 1, catalog::island()),
        hand(&mut g, 1, catalog::lightning_bolt()),
    );
    cast(&mut g, catalog::night_terrors(), &[Target::Player(1)]);
    assert!(g.exile.iter().any(|c| c.id == bolt) && g.players[1].hand.iter().any(|c| c.id == land));
    cast(&mut g, catalog::brainbite(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, land));
    assert_eq!(g.players[0].hand.len(), 1);
    // Nightsnare: one of your choice, or two of theirs.
    for (choose, left) in [(true, 2), (false, 1)] {
        let mut g = pod(3);
        let shocks = [0; 3].map(|_| hand(&mut g, 1, catalog::shock()));
        script(&mut g, vec![DecisionAnswer::Discard(shocks[..usize::from(choose)].to_vec())]);
        cast(&mut g, catalog::nightsnare(), &[Target::Player(1)]);
        assert_eq!(g.players[1].hand.len(), left);
    }
}

#[test]
fn memoricide_strips_every_zone() {
    let mut g = pod(2);
    let bolts = [
        hand(&mut g, 1, catalog::lightning_bolt()),
        g.add_card_to_graveyard(1, catalog::lightning_bolt()),
    ];
    script(&mut g, vec![DecisionAnswer::NamedCard("Lightning Bolt".into())]);
    cast(&mut g, catalog::memoricide(), &[Target::Player(1)]);
    assert!(bolts.iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
}

#[test]
fn eye_spy_may_bin_the_top_card() {
    let mut g = pod(2);
    script(&mut g, vec![yes()]);
    cast(&mut g, catalog::eye_spy(), &[Target::Player(1)]);
    assert_eq!(g.players[1].graveyard.len(), 1);
}

#[test]
fn endure_shields_you_and_yours() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::endure(), &[]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(life(&g, 0) == 20 && on_board(&g, bear));
}

#[test]
fn soulquake_bounces_the_living_and_the_dead() {
    let mut g = pod(3);
    let ids = [
        (0, ready(&mut g, 0, catalog::grizzly_bears())),
        (1, ready(&mut g, 1, catalog::hill_giant())),
        (2, g.add_card_to_graveyard(2, catalog::serra_angel())),
    ];
    let bolt = g.add_card_to_graveyard(2, catalog::lightning_bolt());
    cast(&mut g, catalog::soulquake(), &[]);
    for (seat, id) in ids {
        assert!(g.players[seat].hand.iter().any(|c| c.id == id), "seat {seat}");
    }
    assert!(in_graveyard(&g, 2, bolt));
}

#[test]
fn renewing_touch_shuffles_back_what_it_targets() {
    let mut g = pod(2);
    let (a, b) = (
        g.add_card_to_graveyard(0, catalog::grizzly_bears()),
        g.add_card_to_graveyard(0, catalog::hill_giant()),
    );
    cast(&mut g, catalog::renewing_touch(), &[perm(a)]);
    assert!(g.players[0].library.iter().any(|c| c.id == a) && in_graveyard(&g, 0, b));
}

#[test]
fn strip_bare_spares_the_creature() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let armor = attach(&mut g, catalog::illusionary_armor(), giant);
    assert_eq!(pt(&g, giant), (7, 7));
    // Becoming a target ends the Armor by itself; put a sturdier one on too.
    let kiss = attach(&mut g, catalog::soul_kiss(), giant);
    assert!(!on_board(&g, armor), "the Aura spell targeted its host");
    cast(&mut g, catalog::strip_bare(), &[perm(giant)]);
    assert!(!on_board(&g, kiss) && on_board(&g, giant));
}

#[test]
fn charge_of_the_forever_beast_reads_the_revealed_power() {
    let mut g = pod(2);
    hand(&mut g, 0, catalog::air_elemental());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::charge_of_the_forever_beast(), &[perm(angel)]);
    assert!(!on_board(&g, angel), "4 from the Elemental");
    assert_eq!(g.players[0].hand.len(), 1, "revealed, not spent");
}

#[test]
fn repel_intruders_reads_the_mana() {
    for (color, tokens, countered) in [(Color::White, 2, false), (Color::Blue, 0, true)] {
        let mut g = pod(2);
        let bear = hand(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        g.players[1].mana_pool.add(Color::Green, 2);
        g.priority.player_with_priority = 1;
        let plain = |card_id, target: Option<Target>| GameAction::CastSpell {
            card_id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.perform_action(plain(bear, None)).unwrap();
        let repel = hand(&mut g, 0, catalog::repel_intruders());
        g.players[0].mana_pool.add(color, 1);
        g.players[0].mana_pool.add_colorless(3);
        g.priority.player_with_priority = 0;
        g.perform_action(plain(repel, Some(perm(bear)))).expect("repel");
        drain_stack(&mut g);
        assert_eq!(
            (soldiers(&g, 0), in_graveyard(&g, 1, bear)),
            (tokens, countered),
            "{color:?}"
        );
    }
}

#[test]
fn goblin_war_cry_leaves_one_blocker() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::hill_giant());
    let two = [
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::llanowar_elves()),
    ];
    let elsewhere = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::goblin_war_cry(), &[Target::Player(1)]);
    let barred: Vec<bool> = two.iter().map(|&id| has(&g, id, Keyword::CantBlock)).collect();
    assert_eq!(barred.iter().filter(|b| **b).count(), 1);
    assert!(!has(&g, elsewhere, Keyword::CantBlock) && !has(&g, mine, Keyword::CantBlock));
}

#[test]
fn rhonass_last_stand_leaves_your_lands_tapped() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    cast(&mut g, catalog::rhonass_last_stand(), &[]);
    let snake = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(pt(&g, snake), (5, 4));
    g.do_untap();
    assert!(g.battlefield_find(land).unwrap().tapped);
}

#[test]
fn enters_abilities() {
    // Makes tokens.
    for (def, tokens) in [
        (catalog::hearthcage_giant(), 2),
        (catalog::guardian_of_cloverdell(), 3),
        (catalog::benthicore(), 2),
    ] {
        let (name, mut g) = (def.name, pod(2));
        let id = enters(&mut g, def);
        assert_eq!(soldiers(&g, 0), tokens, "{name}");
        let (target, before): (Vec<Target>, _) = match name {
            "Hearthcage Giant" => (vec![perm(id)], pt(&g, id)),
            _ => (vec![], (0, 0)),
        };
        assert!(activate(&mut g, id, 0, &target), "{name}");
        match name {
            "Hearthcage Giant" => assert_eq!(pt(&g, id), (before.0 + 3, before.1 + 1)),
            "Guardian of Cloverdell" => assert_eq!((life(&g, 0), soldiers(&g, 0)), (21, 2)),
            _ => assert!(has(&g, id, Keyword::Shroud) && soldiers(&g, 0) == 2),
        }
    }
    // Sends something home.
    let mut g = pod(2);
    let (bear, spirit) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::frost_walker()),
    );
    enters(&mut g, catalog::roaming_ghostlight());
    assert!(on_board(&g, bear) != on_board(&g, spirit), "one non-Spirit creature");
    // Silkwrap takes it until it leaves.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wrap = enters(&mut g, catalog::silkwrap());
    assert!(g.exile.iter().any(|c| c.id == bear));
    destroy(&mut g, wrap);
    assert!(on_board(&g, bear));
    // Heartlash Cinder counts its own red pip.
    let mut g = pod(2);
    let cinder = enters(&mut g, catalog::heartlash_cinder());
    assert_eq!(pt(&g, cinder), (2, 1));
    // Ugin's Construct wants something coloured.
    let mut g = pod(2);
    let (ring, bear) = (
        ready(&mut g, 0, catalog::sol_ring()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    let id = enters(&mut g, catalog::ugins_construct());
    assert!(on_board(&g, id) && on_board(&g, ring) && !on_board(&g, bear));
}

#[test]
fn conditional_enters_abilities() {
    for on in [false, true] {
        let mut g = pod(2);
        if on {
            ready(&mut g, 0, catalog::sol_ring());
        }
        enters(&mut g, catalog::scholar_of_stars());
        assert_eq!(g.players[0].hand.len(), usize::from(on), "an artifact: {on}");

        let mut g = pod(2);
        if on {
            g.add_card_to_graveyard(0, catalog::desert());
        }
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, vec![yes()]);
        enters(&mut g, catalog::sand_strangler());
        assert_eq!(on_board(&g, bear), !on, "a buried Desert: {on}");

        let mut g = pod(2);
        g.players[0].attacked_this_turn = on;
        let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let card = hand(&mut g, 1, catalog::island());
        enters(&mut g, catalog::timely_hordemate());
        assert_eq!(on_board(&g, bear), on, "raid: {on}");
        let archer = enters(&mut g, catalog::mardu_skullhunter());
        assert!(g.battlefield_find(archer).unwrap().tapped);
        assert_eq!(in_graveyard(&g, 1, card), on, "raid: {on}");
    }
}

#[test]
fn returns_of_your_own() {
    for take in [false, true] {
        let mut g = pod(3);
        let aura = ready(&mut g, 0, catalog::silkwrap());
        script(&mut g, vec![DecisionAnswer::Bool(take)]);
        enters(&mut g, catalog::geothermal_kami());
        assert_eq!((on_board(&g, aura), life(&g, 0)), (!take, if take { 23 } else { 20 }));

        let mut g = pod(3);
        let land = ready(&mut g, 0, catalog::mountain());
        script(&mut g, vec![DecisionAnswer::Bool(take)]);
        enters(&mut g, catalog::pyroclastic_hellion());
        let hit = if take { 18 } else { 20 };
        assert_eq!((on_board(&g, land), life(&g, 1), life(&g, 2)), (!take, hit, hit));
    }
}

#[test]
fn maulfist_revolutionary_adds_to_each_kind() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    g.battlefield_find_mut(giant)
        .unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 2);
    g.battlefield_find_mut(giant)
        .unwrap()
        .add_counters(CounterType::Shield, 1);
    let id = ready(&mut g, 0, catalog::maulfist_revolutionary());
    for (n, ability) in catalog::maulfist_revolutionary().triggered_abilities.iter().enumerate() {
        let mut ctx = EffectContext::for_ability(id, 0, Some(perm(giant)));
        ctx.targets = vec![perm(giant)];
        g.resolve_effect(&ability.effect, &ctx)
            .expect("as it enters, and as it dies");
        let shields = g.battlefield_find(giant).unwrap().counter_count(CounterType::Shield);
        assert_eq!((p1p1(&g, giant), shields), (3 + n as u32, 2 + n as u32));
    }
    // A bot's aim in a Commander game: its own, best stocked; not an empty one.
    let mut g = pod(2);
    g.seat_commanders(0, vec![catalog::serra_angel()]);
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    for id in [theirs, mine] {
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    }
    enters(&mut g, catalog::maulfist_revolutionary());
    assert_eq!((p1p1(&g, theirs), p1p1(&g, mine)), (1, 2));
}

#[test]
fn adamant_paladins_count_the_mana_spent() {
    // Bug fix: the predicate read a resolution's mana, which an entry has none of.
    for (def, color, small) in [
        (catalog::garenbrig_paladin(), Color::Green, (4, 4)),
        (catalog::locthwain_paladin(), Color::Black, (3, 2)),
    ] {
        for bonus in [0, 1] {
            let mut g = pod(2);
            let total = def.cost.cmc();
            let id = hand(&mut g, 0, def.clone());
            g.players[0].mana_pool.add(color, 2 + bonus as u32);
            g.players[0].mana_pool.add(Color::Red, total - 2 - bonus as u32);
            g.perform_action(GameAction::CastSpell {
                card_id: id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .unwrap();
            drain_stack(&mut g);
            assert_eq!(pt(&g, id), (small.0 + bonus, small.1 + bonus), "{}", def.name);
        }
    }
}

#[test]
fn statics_switch_on() {
    let mut g = pod(2);
    let (spy, sage) = (
        ready(&mut g, 0, catalog::syndicate_infiltrator()),
        ready(&mut g, 0, catalog::gnarled_sage()),
    );
    let spawn = ready(&mut g, 0, catalog::isleback_spawn());
    assert_eq!(
        (pt(&g, spy), pt(&g, sage), pt(&g, spawn)),
        ((3, 3), (4, 4), (8, 16)),
        "ten-card libraries"
    );
    five_values(&mut g);
    g.players[0].cards_drawn_this_turn = 2;
    for seat in 0..2 {
        for _ in 0..11 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    assert_eq!((pt(&g, spy), pt(&g, sage), pt(&g, spawn)), ((5, 5), (4, 6), (4, 8)));
    assert!(has(&g, sage, Keyword::Vigilance));
}

#[test]
fn sewer_crocodile_slips_by_cheaply() {
    for full in [false, true] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::sewer_crocodile());
        if full {
            five_values(&mut g);
        }
        g.players[0].mana_pool.add(Color::Blue, 1);
        let act = GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert_eq!(g.perform_action(act).is_ok(), full);
        drain_stack(&mut g);
        assert_eq!(has(&g, id, Keyword::Unblockable), full);
    }
}

#[test]
fn attack_triggers() {
    let mut g = pod(3);
    let bruiser = ready(&mut g, 0, catalog::bull_rush_bruiser());
    let boar = ready(&mut g, 0, catalog::valakut_fireboar());
    attack(&mut g, boar, 1);
    assert_eq!(pt(&g, boar), (7, 1));
    let mut h = g.clone();
    h.attacking.clear();
    h.step = TurnStep::DeclareAttackers;
    attack(&mut g, bruiser, 1);
    assert!(!has(&g, bruiser, Keyword::FirstStrike), "itself doesn't count");
    ready(&mut h, 0, catalog::aurora_champion());
    attack(&mut h, bruiser, 1);
    assert!(has(&h, bruiser, Keyword::FirstStrike));

    // Unblocked, the Nightstalker costs the defending player a card.
    let mut g = pod(3);
    let stalker = ready(&mut g, 0, catalog::abyssal_nightstalker());
    hand(&mut g, 1, catalog::island());
    hand(&mut g, 2, catalog::island());
    attack(&mut g, stalker, 2);
    while g.step != TurnStep::CombatDamage && g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!((g.players[1].hand.len(), g.players[2].hand.len()), (1, 0));
}

#[test]
fn throwing_knife_is_thrown() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let knife = ready(&mut g, 0, catalog::throwing_knife());
    g.battlefield_find_mut(knife).unwrap().attached_to = Some(bear);
    assert_eq!(pt(&g, bear), (4, 2));
    script(&mut g, vec![yes()]);
    attack(&mut g, bear, 1);
    assert!(in_graveyard(&g, 0, knife));
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn blocking_limits() {
    let (mut g, black) = (pod(2), catalog::black_knight());
    let warlock = ready(&mut g, 0, catalog::dread_warlock());
    let (bear, knight) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, black));
    attack(&mut g, warlock, 1);
    assert!(!block(&mut g, vec![(bear, warlock)]) && block(&mut g, vec![(knight, warlock)]));
    let mut g = pod(2);
    let armasaur = ready(&mut g, 0, catalog::steadfast_armasaur());
    let (bear, giant) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::hill_giant()),
    );
    attack(&mut g, armasaur, 1);
    assert!(block(&mut g, vec![(giant, armasaur)]));
    assert!(!activate(&mut g, armasaur, 0, &[perm(bear)]), "not in combat with it");
    assert!(activate(&mut g, armasaur, 0, &[perm(giant)]));
    assert!(!on_board(&g, giant));
}

#[test]
fn giant_trap_door_spider_takes_an_attacker_with_it() {
    let mut g = pod(3);
    let spider = ready(&mut g, 0, catalog::giant_trap_door_spider());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let attacks = vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(0),
    }];
    g.perform_action(GameAction::DeclareAttackers(attacks)).unwrap();
    assert!(activate(&mut g, spider, 0, &[perm(bear)]));
    assert!([spider, bear].iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
}

#[test]
fn gorilla_pack_follows_the_forests() {
    let mut g = pod(3);
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 2, catalog::forest());
    let pack = ready(&mut g, 0, catalog::gorilla_pack());
    g.step = TurnStep::DeclareAttackers;
    let at = |seat| {
        GameAction::DeclareAttackers(vec![Attack {
            attacker: pack,
            target: AttackTarget::Player(seat),
        }])
    };
    assert!(g.perform_action(at(1)).is_err() && g.perform_action(at(2)).is_ok());
    destroy(&mut g, forest);
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(!on_board(&g, pack));
}

#[test]
fn step_triggers() {
    // Force of Nature: 8 damage, or {G}{G}{G}{G}.
    for paid in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::force_of_nature());
        if paid {
            g.players[0].mana_pool.add(Color::Green, 4);
        }
        script(&mut g, vec![DecisionAnswer::Bool(paid)]);
        upkeep(&mut g, 0);
        assert_eq!(life(&g, 0), if paid { 20 } else { 12 });
    }
    // Furious Spinesplitter: a counter for each opponent dealt damage.
    let mut g = pod(4);
    let ogre = ready(&mut g, 0, catalog::furious_spinesplitter());
    for seat in [0, 1, 3] {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(seat)]);
    }
    end_step(&mut g, 0);
    assert_eq!(p1p1(&g, ogre), 2);
    // Monsoon: only the active player's untapped Islands.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::monsoon());
    let isles = [1, 1, 2].map(|seat| ready(&mut g, seat, catalog::island()));
    let tapped = ready(&mut g, 1, catalog::island());
    g.battlefield_find_mut(tapped).unwrap().tapped = true;
    end_step(&mut g, 1);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20, 18, 20));
    assert_eq!(
        isles.map(|id| g.battlefield_find(id).unwrap().tapped),
        [true, true, false]
    );
    // Aggression: the host dies at its controller's end step unless it attacked.
    for attacked in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        attach(&mut g, catalog::aggression(), bear);
        assert!(has(&g, bear, Keyword::Trample) && has(&g, bear, Keyword::FirstStrike));
        end_step(&mut g, 0);
        assert!(on_board(&g, bear), "not its controller's");
        g.battlefield_find_mut(bear).unwrap().attacked_this_turn = attacked;
        end_step(&mut g, 1);
        assert_eq!(on_board(&g, bear), attacked);
    }
    // Binding Grasp: keep paying to keep it.
    for paid in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        attach(&mut g, catalog::binding_grasp(), bear);
        assert_eq!(
            (g.computed_permanent(bear).unwrap().controller, pt(&g, bear)),
            (0, (2, 3))
        );
        for p in &mut g.players {
            p.mana_pool = Default::default();
        }
        if paid {
            g.players[0].mana_pool.add(Color::Blue, 2);
        }
        script(&mut g, vec![DecisionAnswer::Bool(paid)]);
        upkeep(&mut g, 0);
        assert_eq!(g.computed_permanent(bear).unwrap().controller, usize::from(!paid));
    }
}

#[test]
fn auras_watch_their_host() {
    let mut g = pod(3);
    let giant = ready(&mut g, 1, catalog::air_elemental());
    attach(&mut g, catalog::creature_bond(), giant);
    destroy(&mut g, giant);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 16), "its toughness, to its controller");
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let kiss = attach(&mut g, catalog::soul_kiss(), bear);
    for n in 1..=3 {
        assert!(activate(&mut g, kiss, 0, &[]));
        assert_eq!((pt(&g, bear), life(&g, 0)), ((2 + 2 * n, 2 + 2 * n), 20 - n));
    }
    assert!(!activate(&mut g, kiss, 0, &[]), "no more than three times");
}

#[test]
fn frost_walker_melts_when_targeted() {
    let mut g = pod(2);
    let walker = ready(&mut g, 0, catalog::frost_walker());
    cast(&mut g, catalog::lightning_blow(), &[perm(walker)]);
    assert!(!on_board(&g, walker));
}

#[test]
fn activated_abilities() {
    let mut g = pod(2);
    let relic = ready(&mut g, 0, catalog::implements_of_sacrifice());
    script(&mut g, vec![DecisionAnswer::Color(Color::Red)]);
    let reds = |g: &GameState| g.players[0].mana_pool.amount(Color::Red);
    assert!(activate(&mut g, relic, 0, &[]));
    assert_eq!((reds(&g), on_board(&g, relic)), (7, false));
    // Aven Augur works only in your upkeep.
    let augur = ready(&mut g, 0, catalog::aven_augur());
    let two = [
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::hill_giant()),
    ];
    assert!(!activate(&mut g, augur, 0, &two.map(perm)));
    g.step = TurnStep::Upkeep;
    assert!(activate(&mut g, augur, 0, &two.map(perm)));
    assert!(two.iter().all(|id| g.players[1].hand.iter().any(|c| c.id == *id)));
    // Survivor of the Unseen: two cards up, one back on top.
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::survivor_of_the_unseen());
    let deck = g.players[0].library.len();
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((g.players[0].hand.len(), g.players[0].library.len()), (1, deck - 1));
}

#[test]
fn sustaining_spirit_keeps_you_at_one() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sustaining_spirit());
    g.players[0].life = 2;
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 1);
}

#[test]
fn tamanoa_drinks_noncreature_damage() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::tamanoa());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 0), 23);
    let tim = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, tim, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (23, 16), "a creature's damage doesn't");
}

#[test]
fn voidstone_gargoyle_names_a_card() {
    let mut g = pod(2);
    let (ring, bear) = (
        ready(&mut g, 1, catalog::prodigal_sorcerer()),
        hand(&mut g, 1, catalog::prodigal_sorcerer()),
    );
    script(&mut g, vec![DecisionAnswer::NamedCard("Prodigal Sorcerer".into())]);
    enters(&mut g, catalog::voidstone_gargoyle());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let ping = GameAction::ActivateAbility {
        card_id: ring,
        ability_index: 0,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    let cast = GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(ping).is_err() && g.perform_action(cast).is_err());
}

#[test]
fn phalanx_vanguard_and_vizier_count_arrivals() {
    let mut g = pod(2);
    let vanguard = ready(&mut g, 0, catalog::phalanx_vanguard());
    enters(&mut g, catalog::sol_ring());
    assert_eq!(pt(&g, vanguard), (3, 2));
    // Four cards leave together: three Islands and the Crypt itself.
    let mut g = pod(2);
    let vizier = ready(&mut g, 0, catalog::rakshasa_vizier());
    for seat in [0, 0, 0, 1] {
        g.add_card_to_graveyard(seat, catalog::island());
    }
    let crypt = ready(&mut g, 0, catalog::tormods_crypt());
    assert!(activate(&mut g, crypt, 0, &[Target::Player(0)]));
    assert_eq!(p1p1(&g, vizier), 4);
}

/// CR 603.2c — one manifest however many blockers the Beast damages.
#[test]
fn arashin_war_beast_manifests_once_a_combat() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::arashin_war_beast());
    let two = [
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    ];
    attack(&mut g, beast, 1);
    assert!(block(&mut g, two.iter().map(|&b| (b, beast)).collect()));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.battlefield.iter().filter(|c| c.face_down).count(), 1);
}

#[test]
fn aleshas_vanguard_dashes_home() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::aleshas_vanguard());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("dash");
    drain_stack(&mut g);
    assert!(has(&g, id, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(g.players[0].hand.iter().any(|c| c.id == id));
}
