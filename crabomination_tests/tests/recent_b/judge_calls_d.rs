//! Judge questions, fourth part: being targeted, triggers in piles, tokens and zones.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, shortcut};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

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

fn counters(g: &mut GameState, id: CardId, kind: CounterType, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(kind, n);
}

#[test]
fn cr_602_2_equip_targets_its_host() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::phantasmal_bear());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear), "becoming the target of an equip ability is enough");
}

#[test]
fn cr_702_21_ward_on_a_second_target() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::kira_great_glass_spinner());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(on_board(&g, bear), "countered the first time");
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
}

#[test]
fn cr_603_3b_the_active_players_triggers_go_on_first() {
    // Each upkeep-end draw: with both at one life and the same trigger, the nonactive player's resolves first.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    ready(&mut g, 1, catalog::blood_artist());
    g.players[0].life = 1;
    g.players[1].life = 1;
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ev = g
        .resolve_effect(
            &Effect::Destroy { what: crabomination::effect::Selector::This },
            &crabomination::game::effects::EffectContext::for_ability(bear, 0, None),
        )
        .unwrap();
    g.dispatch_triggers_for_events(&ev);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(1)));
}

#[test]
fn cr_111_tokens_leave_and_are_gone() {
    let mut g = pod(2);
    resolve(&mut g, &shortcut::mint_treasures(1), CardId(0), 0);
    let gem = tokens(&g, 0)[0];
    cast(&mut g, catalog::capsize(), &[perm(gem)]);
    assert!(g.find_card_anywhere(gem).is_none());
    // Flickered, it doesn't come back.
    resolve(&mut g, &shortcut::mint_lorehold_spirits(1), CardId(0), 0);
    let ghost = tokens(&g, 0)[0];
    cast(&mut g, catalog::cloudshift(), &[perm(ghost)]);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn cr_700_4_dies_is_from_the_battlefield() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    hand(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &shortcut::discard(crabomination::effect::Selector::You, 1, false), CardId(0), 0);
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn cr_712_a_clone_of_the_back_of_a_card() {
    let mut g = pod(2);
    let delver = ready(&mut g, 0, catalog::delver_of_secrets());
    resolve(&mut g, &Effect::Transform { what: crabomination::effect::Selector::This }, delver, 0);
    assert_eq!(pt(&g, delver), (3, 2));
    let image = hand(&mut g, 0, catalog::phantasmal_image());
    script(&mut g, [DecisionAnswer::Cards(vec![delver])]);
    assert!(cast_x(&mut g, image, &[], None, None));
    assert_eq!((pt(&g, image), has(&g, image, Keyword::Flying)), ((3, 2), true));
    resolve(&mut g, &Effect::Transform { what: crabomination::effect::Selector::This }, image, 0);
    assert_eq!(pt(&g, image), (3, 2), "one face only");
}

#[test]
fn cr_122_1b_a_flying_counter_outlasts_an_earlier_strip() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::turn_to_frog(), &[perm(bear)]);
    resolve(
        &mut g,
        &Effect::AddKeywordCounter { what: crabomination::effect::Selector::This, keyword: Keyword::Flying, amount: crabomination::effect::Value::ONE },
        bear,
        0,
    );
    assert!(has(&g, bear, Keyword::Flying));
}

#[test]
fn cr_704_5q_counters_annihilate() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    counters(&mut g, bear, CounterType::PlusOnePlusOne, 3);
    counters(&mut g, bear, CounterType::MinusOneMinusOne, 2);
    g.check_state_based_actions();
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), count(&g, bear, CounterType::MinusOneMinusOne)), (1, 0));
}

#[test]
fn cr_514_2_damage_and_pumps_wear_off_together() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(on_board(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, bear));
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn cr_508_4_put_in_attacking_was_not_declared() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::hero_of_bladehold());
    ready(&mut g, 0, catalog::cathars_crusade());
    attack(&mut g, hero, 1);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 2);
    combat(&mut g);
    // Two entered: the Crusade twice, for Hero and both Soldiers; battle cry reaches them if they came first.
    assert!([11, 13].contains(&(20 - life(&g, 1))), "{}", 20 - life(&g, 1));
}

#[test]
fn cr_701_19_regeneration_and_a_sacrifice() {
    let mut g = pod(2);
    let troll = ready(&mut g, 0, catalog::troll_ascetic());
    assert!(activate(&mut g, troll, 0, &[]));
    destroy(&mut g, troll);
    assert!(on_board(&g, troll) && tapped(&g, troll));
    assert!(activate(&mut g, troll, 0, &[]));
    resolve(&mut g, &Effect::SacrificeSource, troll, 0);
    assert!(!on_board(&g, troll));
}

#[test]
fn cr_706_9_a_stolen_token_and_its_owner() {
    let mut g = pod(2);
    resolve(&mut g, &shortcut::mint_lorehold_spirits(1), CardId(0), 1);
    let ghost = tokens(&g, 1)[0];
    let aura = cast(&mut g, catalog::control_magic(), &[perm(ghost)]);
    assert_eq!(g.battlefield_find(ghost).unwrap().controller, 0);
    cast(&mut g, catalog::disenchant(), &[perm(aura)]);
    assert_eq!(g.battlefield_find(ghost).unwrap().controller, 1);
}

#[test]
fn cr_116_a_land_put_by_an_effect_is_not_played() {
    let mut g = pod(2);
    let forest = hand(&mut g, 0, catalog::forest());
    g.perform_action(GameAction::PlayLand(forest)).unwrap();
    let second = hand(&mut g, 0, catalog::forest());
    assert!(g.perform_action(GameAction::PlayLand(second)).is_err());
    let growth = on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(growth))]);
    cast(&mut g, catalog::rampant_growth(), &[]);
    assert!(on_board(&g, growth));
}

#[test]
fn cr_104_3c_a_draw_from_nothing_waits_for_the_check() {
    let mut g = pod(2);
    g.players[0].library.truncate(1);
    announce(&mut g, 0, catalog::divination(), &[]);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(1)));
}

#[test]
fn cr_104_4a_both_at_zero_is_a_draw() {
    let mut g = pod(2);
    for p in &mut g.players {
        p.life = 2;
    }
    announce(&mut g, 0, catalog::flame_rift(), &[]);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(None));
}

#[test]
fn cr_702_16_protection_does_not_undo_what_is_not_targeted() {
    let mut g = pod(2);
    let knight = ready(&mut g, 1, catalog::white_knight());
    assert!(!legal(&g, catalog::doom_blade(), &[perm(knight)]));
    cast(&mut g, catalog::damnation(), &[]);
    assert!(!on_board(&g, knight));
    // Pestilence's damage is prevented.
    let knight = ready(&mut g, 1, catalog::white_knight());
    let plague = ready(&mut g, 0, catalog::pestilence());
    assert!(activate(&mut g, plague, 0, &[]));
    assert!(activate(&mut g, plague, 0, &[]));
    assert!(on_board(&g, knight));
}
