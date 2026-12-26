//! Judge questions, sixth part: what comes up at a Commander table.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value, shortcut};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

/// Seat `seat`'s cast, left on the stack.
fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, now(def));
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    id
}

fn draws(g: &mut GameState, seat: usize, k: i32) {
    resolve(g, &Effect::Draw { who: Selector::You, amount: Value::Const(k) }, CardId(0), seat);
}

#[test]
fn cr_603_2_grave_pact_with_two_dictates() {
    let mut g = edh(3);
    ready(&mut g, 0, now(catalog::grave_pact()));
    ready(&mut g, 0, now(catalog::dictate_of_erebos()));
    for seat in 1..3 {
        for _ in 0..3 {
            ready(&mut g, seat, catalog::grizzly_bears());
        }
    }
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(named(&g, "Grizzly Bears"), 2, "two each from each opponent");
}

#[test]
fn cr_104_3e_pact_unpaid_and_paid() {
    for (lands, over) in [(0, true), (5, false)] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::island());
        }
        let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
        cast(&mut g, catalog::pact_of_negation(), &[perm(spell)]);
        assert_eq!(life(&g, 0), 20);
        g.players[0].mana_pool.empty();
        until(&mut g, 1, TurnStep::PreCombatMain);
        script(&mut g, [yes()]);
        for _ in 0..200 {
            if g.is_game_over() || (g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain) {
                break;
            }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.is_game_over(), over, "{lands} lands");
    }
}

#[test]
fn cr_702_11_the_one_ring_protects_until_your_next_turn() {
    let mut g = pod(2);
    cast(&mut g, catalog::the_one_ring(), &[]);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    let g2 = &mut g.clone();
    let bolt = hand(g2, 1, catalog::lightning_bolt());
    flood(g2, 1);
    let at_me = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g2.perform_action(at_me).is_err());
    attack(&mut g, bear, 0);
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
    until(&mut g, 0, TurnStep::PreCombatMain);
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
}

#[test]
fn cr_121_bowmasters_and_the_draw_step() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::orcish_bowmasters());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(tokens(&g, 0).len(), 0, "the first card of the draw step is free");
    draws(&mut g, 1, 2);
    let army = tokens(&g, 0);
    assert_eq!((army.len(), count(&g, army[0], CounterType::PlusOnePlusOne)), (1, 2));
}

#[test]
fn cr_101_2_who_drannith_magistrate_stops() {
    let mut g = edh(2);
    ready(&mut g, 1, catalog::drannith_magistrate());
    let dog = g.players[0].commanders[0];
    if let Some(i) = g.exile.iter().position(|c| c.id == dog) {
        let c = g.exile.remove(i);
        g.players[0].command.push(c);
    }
    flood(&mut g, 0);
    let again = GameAction::CastFromCommandZone {
        card_id: dog,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    };
    assert!(g.perform_action(again).is_err());
    cast(&mut g, catalog::grizzly_bears(), &[]);
}

#[test]
fn cr_701_19_an_opposition_agent_searches() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::opposition_agent());
    let forest = g.add_card_to_library(1, catalog::forest());
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::rampant_growth(), &[]);
    drain_stack(&mut g);
    assert!(exiled(&g, forest) || g.exile.iter().any(|c| c.owner == 1 && c.definition.is_land()), "found, exiled and theirs to play");
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 0);
}

#[test]
fn cr_104_2b_oracle_with_an_empty_library() {
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::NamedCard("Black Lotus".into())]);
    cast(&mut g, catalog::demonic_consultation(), &[]);
    assert_eq!(g.players[0].library.len(), 0);
    cast(&mut g, catalog::thassas_oracle(), &[]);
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_104_3b_angels_grace_and_an_ad_nauseam() {
    let mut g = pod(2);
    g.players[0].life = 5;
    cast(&mut g, catalog::angels_grace(), &[]);
    for _ in 0..6 {
        on_top(&mut g, 0, catalog::craw_wurm());
    }
    script(&mut g, (0..5).map(|_| yes()));
    cast(&mut g, catalog::ad_nauseam(), &[]);
    assert!(!g.is_game_over() && life(&g, 0) <= 0);
    end_step(&mut g, 0);
    for _ in 0..40 {
        if g.is_game_over() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(1)));
}

#[test]
fn cr_104_4_the_drain_pair_kills_the_table() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::sanguine_bond());
    ready(&mut g, 0, catalog::exquisite_blood());
    g.players[2].life = 1;
    let ev = g
        .resolve_effect(&shortcut::gain_life(1), &crabomination::game::effects::EffectContext::for_ability(CardId(0), 0, None))
        .unwrap();
    g.dispatch_triggers_for_events(&ev);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_704_5j_mirror_box_lets_them_stay() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mirror_box());
    let a = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    let b = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.check_state_based_actions();
    assert!(on_board(&g, a) && on_board(&g, b));
    assert_eq!(pt(&g, a), (4, 4), "+1/+1 as a legend, +1/+1 for the other");
}

#[test]
fn cr_707_a_spark_double_of_a_commander() {
    let mut g = edh(2);
    let dog = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(dog))]);
    let twin = cast(&mut g, catalog::spark_double(), &[]);
    assert!(on_board(&g, dog) && on_board(&g, twin));
    assert_eq!((pt(&g, twin), g.battlefield_find(twin).unwrap().definition.is_legendary()), ((3, 3), false));
    assert!(!g.is_commander(twin));
}

#[test]
fn cr_603_2d_teysa_doubles_a_death_trigger() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teysa_karlov());
    ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

#[test]
fn cr_508_isshin_and_an_attack_trigger() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::isshin_two_heavens_as_one());
    let hero = ready(&mut g, 0, catalog::hero_of_bladehold());
    attack(&mut g, hero, 1);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 4);
}

#[test]
fn cr_502_seedborn_and_stasis() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::stasis());
    ready(&mut g, 0, catalog::seedborn_muse());
    let mine = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::island());
    for id in [mine, theirs] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((tapped(&g, mine), tapped(&g, theirs)), (true, true), "no untap step, so nothing untaps in it");
}

#[test]
fn cr_305_2_land_drops_add_up() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::azusa_lost_but_seeking());
    ready(&mut g, 0, catalog::exploration());
    let lands: Vec<_> = (0..5).map(|_| hand(&mut g, 0, catalog::forest())).collect();
    let played = lands.into_iter().filter(|&id| g.perform_action(GameAction::PlayLand(id)).is_ok()).count();
    assert_eq!(played, 4);
}

#[test]
fn cr_707_a_scute_swarm_that_copies_itself() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::scute_swarm());
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    for want in [2, 4, 8] {
        let land = hand(&mut g, 0, catalog::forest());
        g.players[0].lands_played_this_turn = 0;
        g.perform_action(GameAction::PlayLand(land)).unwrap();
        drain_stack(&mut g);
        assert_eq!(named(&g, "Scute Swarm"), want);
    }
}

#[test]
fn cr_707_a_stage_that_becomes_a_dark_depths() {
    let mut g = pod(2);
    let stage = ready(&mut g, 0, catalog::thespians_stage());
    let depths = ready(&mut g, 0, catalog::dark_depths());
    g.battlefield_find_mut(depths).unwrap().add_counters(CounterType::Ice, 10);
    let copy = (0..3).any(|i| {
        let mut h = g.clone();
        let ok = activate(&mut h, stage, i, &[perm(depths)]);
        ok && named(&h, "Marit Lage") == 1
    });
    assert!(copy, "no ice on the copy, and the legend rule keeps it");
}

#[test]
fn cr_704_gravecrawler_goes_infinite() {
    let mut g = pod(2);
    let crawler = ready(&mut g, 0, catalog::gravecrawler());
    ready(&mut g, 0, catalog::diregraf_ghoul());
    let artist = ready(&mut g, 0, catalog::blood_artist());
    let _ = artist;
    for _ in 0..3 {
        destroy(&mut g, crawler);
        assert!(in_graveyard(&g, 0, crawler));
        g.players[0].mana_pool.add(Color::Black, 1);
        g.perform_action(GameAction::CastFlashback { card_id: crawler, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, crawler));
    }
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn cr_702_12_indestructible_and_what_gets_past_it() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::avacyn_angel_of_hope());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::blasphemous_act(), &[]);
    assert!(on_board(&g, angel) && on_board(&g, bear));
    let toxic = hand(&mut g, 0, catalog::toxic_deluge());
    assert!(cast_x(&mut g, toxic, &[], Some(2), None));
    assert!(!on_board(&g, bear) && on_board(&g, angel));
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn cr_613_coat_of_arms_counts_both_ways() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::coat_of_arms());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    ready(&mut g, 1, catalog::elvish_mystic());
    let ling = ready(&mut g, 1, catalog::woodland_changeling());
    assert_eq!((pt(&g, elf), pt(&g, ling)), ((3, 3), (4, 4)));
}

#[test]
fn cr_602_rings_of_brighthearth_copies_a_fetch() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rings_of_brighthearth());
    ready(&mut g, 0, catalog::mirari());
    let field = ready(&mut g, 0, catalog::evolving_wilds());
    script(&mut g, [yes()]);
    assert!(activate(&mut g, field, 0, &[]));
    let lands = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_basic()).count();
    assert_eq!(lands, 2);
}

#[test]
fn cr_500_7_two_extra_turns_and_the_later_first() {
    let mut g = pod(2);
    cast(&mut g, catalog::time_warp(), &[Target::Player(0)]);
    cast(&mut g, catalog::time_warp(), &[Target::Player(1)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(g.players.iter().all(|p| p.extra_turns == 0));
}

#[test]
fn cr_702_19_triumph_of_the_hordes() {
    let mut g = pod(2);
    let team: Vec<_> = (0..5).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    cast(&mut g, catalog::triumph_of_the_hordes(), &[]);
    assert!(has(&g, team[0], Keyword::Infect));
    let all: Vec<_> = team.iter().map(|&id| (id, 1)).collect();
    attack_all(&mut g, &all);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!((g.game_over, life(&g, 1)), (Some(Some(0)), 20));
}

#[test]
fn cr_603_a_smothering_tithe_on_a_wheel() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::smothering_tithe());
    resolve(&mut g, &Effect::Draw { who: shortcut::each_opponent(), amount: Value::Const(2) }, CardId(0), 0);
    assert_eq!(tokens(&g, 0).len(), 4);
}

#[test]
fn cr_118_9_orcish_and_free_spells_under_a_remora() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mystic_remora());
    let held = cards(&g, 0);
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::grizzly_bears(), &[]);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held, "creature spells are free of it");
    announce(&mut g, 1, catalog::divination(), &[]);
    g.players[1].mana_pool.empty();
    script(&mut g, [yes()]);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_603_purphoros_sees_every_token() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::purphoros_god_of_the_forge());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!((life(&g, 1), life(&g, 2)), (16, 16));
}
