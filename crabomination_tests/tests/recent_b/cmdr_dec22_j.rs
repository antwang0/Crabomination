//! `decks::cmdr_dec22_j` — cards that each needed one small primitive.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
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

fn at(g: &mut GameState, step: TurnStep) {
    g.step = step;
    g.fire_step_triggers(step);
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

fn reanimate(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    let ev = g.resolve_effect(&Effect::Move { what: Selector::This, to }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// Spark of Creativity: damage by the exiled card's mana value, or the card.
#[test]
fn spark_of_creativity_burns_or_lends() {
    for burn in [true, false] {
        let mut g = pod(2);
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let top = g.add_card_to_library(0, catalog::colossapede());
        g.players[0].library.rotate_right(1);
        script(&mut g, vec![DecisionAnswer::Bool(burn)]);
        cast(&mut g, catalog::spark_of_creativity(), &[perm(giant)]);
        assert_eq!(in_graveyard(&g, 1, giant), burn);
        let play = g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: top,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(play.is_ok(), !burn, "{play:?}");
    }
}

/// Rainbow Vale changes hands once, at the next end step.
#[test]
fn rainbow_vale_moves_on() {
    let mut g = pod(2);
    let vale = ready(&mut g, 0, catalog::rainbow_vale());
    assert!(activate(&mut g, vale, 0, &[]));
    assert_eq!(g.battlefield_find(vale).unwrap().controller, 0);
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(vale).unwrap().controller, 1);
}

/// CR 614.1a: Mistcaller exiles the uncast card and lets the token through.
#[test]
fn mistcaller_spares_tokens() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let caller = ready(&mut g, 0, catalog::mistcaller());
    assert!(activate(&mut g, caller, 0, &[]));
    reanimate(&mut g, bear);
    assert!(g.exile.iter().any(|c| c.id == bear));
    cast(&mut g, catalog::kin_tree_invocation(), &[]);
    ready(&mut g, 0, catalog::hill_giant());
    cast(&mut g, catalog::kin_tree_invocation(), &[]);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 1);
    let wurm = enters(&mut g, catalog::colossapede());
    assert!(g.battlefield_find(wurm).is_some(), "a cast creature enters");
}

/// Ashling's Prerogative: zero is even; the other parity enters tapped.
#[test]
fn ashlings_prerogative_splits_by_parity() {
    for (mode, bear_hastes) in [(0usize, false), (1, true)] {
        let mut g = pod(2);
        script(&mut g, vec![DecisionAnswer::Mode(mode)]);
        enters(&mut g, catalog::ashlings_prerogative());
        let bear = enters(&mut g, catalog::grizzly_bears());
        assert_eq!(has(&g, bear, Keyword::Haste), bear_hastes);
        assert_eq!(g.battlefield_find(bear).unwrap().tapped, !bear_hastes);
    }
}

/// Meek Attack reads printed power plus toughness in hand and sacrifices later.
#[test]
fn meek_attack_drops_the_small() {
    let mut g = pod(2);
    let attack = ready(&mut g, 0, catalog::meek_attack());
    let big = g.add_card_to_hand(0, catalog::hill_giant());
    let small = g.add_card_to_hand(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Cards(vec![small])]);
    assert!(activate(&mut g, attack, 0, &[]));
    assert!(has(&g, small, Keyword::Haste) && in_hand(&g, 0, big));
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, small));
}

/// CR 702.24a: Infernal Darkness wants {B} and 1 life per age counter, both or
/// neither, and lands make only {B} under it.
#[test]
fn infernal_darkness_costs_both() {
    for (swamps, life, stays) in [(1, 20, true), (0, 20, false), (1, 1, false)] {
        let mut g = pod(2);
        let dark = ready(&mut g, 0, catalog::infernal_darkness());
        for _ in 0..swamps {
            ready(&mut g, 0, catalog::island());
        }
        g.players[0].life = life;
        at(&mut g, TurnStep::Untap);
        g.step = TurnStep::Upkeep;
        g.process_cumulative_upkeep();
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(dark).is_some(), stays, "{swamps} lands at {life}");
        assert_eq!(g.players[0].life, life - i32::from(stays));
    }
}

/// CR 613.4b: Withercrown sets power alone; the crown's upkeep is its host's.
#[test]
fn withercrown_sets_only_power() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(wurm).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    cast(&mut g, catalog::withercrown(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (1, 5));
    for (sacrifice, lost) in [(false, 1), (true, 0)] {
        let before = g.players[1].life;
        g.active_player_idx = 1;
        script(&mut g, vec![DecisionAnswer::Bool(sacrifice)]);
        at(&mut g, TurnStep::Upkeep);
        assert_eq!(g.players[1].life, before - lost);
        assert_eq!(in_graveyard(&g, 1, wurm), sacrifice);
    }
}

/// CR 601.2f: Hurkyl's Final Meditation costs {3} more on another's turn.
#[test]
fn hurkyls_final_meditation_taxes_other_turns() {
    for (turn, colorless, ok) in [(0, 4, true), (1, 4, false), (1, 7, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = turn;
        let id = g.add_card_to_hand(0, catalog::hurkyls_final_meditation());
        g.players[0].mana_pool.add(Color::Blue, 3);
        g.players[0].mana_pool.add_colorless(colorless);
        g.priority.player_with_priority = 0;
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "turn of {turn}, {colorless} colorless");
        if ok {
            drain_stack(&mut g);
            assert!(in_hand(&g, 1, bear));
        }
    }
}

/// Spectral Adversary: two payments, two counters, up to two phased out.
#[test]
fn spectral_adversary_pays_twice() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::sol_ring());
    let id = g.add_card_to_hand(0, catalog::spectral_adversary());
    g.players[0].mana_pool.add(Color::Blue, 6);
    script(
        &mut g,
        vec![
            DecisionAnswer::Bool(true),
            DecisionAnswer::Bool(true),
            DecisionAnswer::Target(perm(a)),
            DecisionAnswer::Target(perm(b)),
        ],
    );
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("adversary");
    drain_stack(&mut g);
    assert_eq!(p1p1(&g, id), 2);
    assert!(g.battlefield_find(a).is_none() && g.battlefield_find(b).is_none(), "phased out");
}

/// CR 701.42: Graf Rats needs its partner, owned and controlled.
#[test]
fn graf_rats_meld_with_the_scavengers() {
    for partner in [false, true] {
        let mut g = pod(2);
        let rats = ready(&mut g, 0, catalog::graf_rats());
        if partner {
            ready(&mut g, 0, catalog::midnight_scavengers());
        }
        at(&mut g, TurnStep::BeginCombat);
        let host = g.battlefield.iter().find(|c| c.definition.name == "Chittering Host").map(|c| c.id);
        assert_eq!(host.is_some(), partner);
        assert_eq!(g.battlefield_find(rats).is_some_and(|c| c.definition.name == "Graf Rats"), !partner);
        if let Some(host) = host {
            assert_eq!(pt(&g, host), (5, 6));
        }
    }
}

/// CR 614.1c: no untapped Mountain, no Trading Post.
#[test]
fn balduvian_trading_post_eats_a_mountain() {
    for (tapped, stays) in [(false, true), (true, false)] {
        let mut g = pod(2);
        let mountain = ready(&mut g, 0, catalog::mountain());
        g.battlefield_find_mut(mountain).unwrap().tapped = tapped;
        let post = g.add_card_to_hand(0, catalog::balduvian_trading_post());
        g.perform_action(GameAction::PlayLand(post)).expect("land");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(post).is_some(), stays);
        assert_eq!(in_graveyard(&g, 0, mountain), stays);
    }
}

/// Anointed Peacekeeper taxes opponents' namesakes, not its controller's.
#[test]
fn anointed_peacekeeper_taxes_opponents_only() {
    for (seat, mana, ok) in [(1usize, 2, false), (1, 4, true), (0, 2, true)] {
        let mut g = pod(2);
        script(&mut g, vec![DecisionAnswer::NamedCard("Grizzly Bears".into())]);
        enters(&mut g, catalog::anointed_peacekeeper());
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        for p in &mut g.players {
            p.mana_pool = Default::default();
        }
        let bear = g.add_card_to_hand(seat, catalog::grizzly_bears());
        g.players[seat].mana_pool.add(Color::Green, mana);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: bear,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "seat {seat} with {mana}");
    }
}

/// Cemetery Desecrator scales by the exiled card and never exiles itself.
#[test]
fn cemetery_desecrator_spends_a_grave() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let wurm = g.add_card_to_graveyard(1, catalog::craw_wurm());
    script(
        &mut g,
        vec![
            DecisionAnswer::Cards(vec![wurm]),
            DecisionAnswer::Mode(1),
            DecisionAnswer::Target(perm(giant)),
        ],
    );
    enters(&mut g, catalog::cemetery_desecrator());
    assert!(g.exile.iter().any(|c| c.id == wurm));
    assert!(in_graveyard(&g, 1, giant));
}

/// Urza's Sylex leaves six lands a player; its own exile finds a planeswalker.
#[test]
fn urzas_sylex_leaves_six_lands() {
    let mut g = pod(3);
    let sylex = ready(&mut g, 0, catalog::urzas_sylex());
    for seat in 0..3 {
        for _ in 0..(5 + seat) {
            ready(&mut g, seat, catalog::island());
        }
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    let walker = g.add_card_to_library(0, catalog::jiang_yanggu());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(walker))]);
    assert!(activate(&mut g, sylex, 0, &[]));
    let left: Vec<usize> = (0..3).map(|s| g.battlefield.iter().filter(|c| c.controller == s).count()).collect();
    assert_eq!(left, [5, 6, 6]);
    assert!(in_hand(&g, 0, walker));
}

/// CR 614: Contamination's lands all make {B}, and the auto-payer knows it — a
/// {1}{B}{B} spell is castable off three Islands, a blue one off none.
#[test]
fn contaminated_lands_pay_black() {
    for (contaminated, def, ok) in [
        (true, catalog::murder(), true),
        (false, catalog::murder(), false),
        (true, catalog::leapfrog(), false),
        (false, catalog::leapfrog(), true),
    ] {
        let mut g = pod(2);
        if contaminated {
            ready(&mut g, 1, catalog::contamination());
        }
        for _ in 0..3 {
            ready(&mut g, 0, catalog::island());
        }
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let name = def.name;
        let target = (name == "Murder").then(|| perm(bear));
        let id = g.add_card_to_hand(0, def);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "{name}, contaminated: {contaminated}: {cast:?}");
    }
}
