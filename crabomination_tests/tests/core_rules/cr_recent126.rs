//! A spell's cast history belongs to that spell and the permanent it becomes
//! (CR 400.7): the fourteenth `modern_decks` Commander run's paired-path
//! probes, cast vs put onto the battlefield. Each fails without
//! `CardData::forget_cast_history`.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn mv(g: &mut GameState, id: CardId, to: ZoneDest) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let mut events = Vec::new();
    g.move_card_to(id, &to, &ctx, &mut events);
    drain_stack(g);
}

fn onto() -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }
}

fn hand() -> ZoneDest {
    ZoneDest::Hand(PlayerRef::You)
}

fn mana(g: &mut GameState, color: Color, n: u32, generic: u32) {
    g.players[0].mana_pool.add(color, n);
    g.players[0].mana_pool.add_colorless(generic);
}

fn cast(g: &mut GameState, id: CardId, x_value: Option<u32>) {
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value })
        .expect("cast");
    drain_stack(g);
}

fn cast_alt(g: &mut GameState, id: CardId) {
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("alternative cast");
    drain_stack(g);
}

fn end_step(g: &mut GameState) {
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

/// CR 702.109a / 400.7 — a dashed creature returned to hand and then cast for
/// its mana cost isn't dashed: no second bounce at the end step.
#[test]
fn cr_702_109a_a_dash_recast_for_its_mana_cost_stays() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::screamreach_brawler());
    mana(&mut g, Color::Red, 1, 1);
    cast_alt(&mut g, id);
    end_step(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == id), "the dash bounce");
    mana(&mut g, Color::Red, 1, 2);
    cast(&mut g, id, None);
    end_step(&mut g);
    assert!(g.battlefield_find(id).is_some(), "cast for {{2}}{{R}}, not dashed");
}

/// CR 702.74a / 400.7 — an evoked Mulldrifter regrown and hard-cast isn't
/// evoked again: it stays.
#[test]
fn cr_702_74a_an_evoked_card_hard_cast_later_stays() {
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::mulldrifter());
    mana(&mut g, Color::Blue, 1, 2);
    cast_alt(&mut g, id);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "evoked and sacrificed");
    mv(&mut g, id, hand());
    mana(&mut g, Color::Blue, 1, 4);
    cast(&mut g, id, None);
    assert!(g.battlefield_find(id).is_some(), "cast for {{4}}{{U}}, not evoked");
}

/// CR 702.152a / 400.7 — a blitzed creature returned to hand and cast for its
/// mana cost isn't sacrificed at the end step.
#[test]
fn cr_702_152a_a_blitz_recast_for_its_mana_cost_stays() {
    let mut g = two_player_game();
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::swamp());
    }
    let id = g.add_card_to_hand(0, catalog::tenacious_underdog());
    mana(&mut g, Color::Black, 2, 2);
    cast_alt(&mut g, id);
    end_step(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "the blitz sacrifice");
    mv(&mut g, id, hand());
    mana(&mut g, Color::Black, 1, 1);
    cast(&mut g, id, None);
    end_step(&mut g);
    assert!(g.battlefield_find(id).is_some(), "cast for {{1}}{{B}}, not blitzed");
}

/// CR 107.3m / 400.7 — X is 0 for a permanent that wasn't cast: a reanimated
/// Dune Drifter (once cast with X = 3) returns nothing with mana value 2.
#[test]
fn cr_107_3m_a_reanimated_x_permanent_reads_x_as_zero() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::dune_drifter());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    cast(&mut g, id, Some(3));
    mv(&mut g, id, ZoneDest::Graveyard);
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    mv(&mut g, id, onto());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bears), "MV 2 > X = 0");
}

/// CR 601.2h / 400.7 — "the amount of mana spent to cast it" is 0 for a
/// permanent put onto the battlefield: a reanimated Astelli Reclaimer (once
/// hard-cast for five) returns no Mind Stone.
#[test]
fn cr_601_2h_a_reanimated_permanent_spent_no_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::astelli_reclaimer());
    mana(&mut g, Color::White, 2, 3);
    cast(&mut g, id, None);
    mv(&mut g, id, ZoneDest::Graveyard);
    let stone = g.add_card_to_graveyard(0, catalog::mind_stone());
    mv(&mut g, id, onto());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == stone), "MV 2 > 0 mana spent");
}

/// CR 400.7 — a countered spell's "cast from your hand" doesn't follow the
/// card: Patched Plaything countered and then reanimated enters without its
/// two -1/-1 counters.
#[test]
fn cr_400_7_a_countered_spells_cast_zone_doesnt_follow_it() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::patched_plaything());
    mana(&mut g, Color::White, 1, 2);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    let mut ctx = EffectContext::for_spell(1, None, 0, 0);
    ctx.targets = vec![Target::Permanent(id)];
    g.resolve_effect(&Effect::CounterSpell { what: Selector::Target(0) }, &ctx).expect("counter");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "countered");
    mv(&mut g, id, onto());
    let p = g.battlefield_find(id).expect("reanimated");
    assert_eq!(p.counter_count(CounterType::MinusOneMinusOne), 0, "not cast from hand");
}

/// CR 113.7a / 702.15b / 702.2b — an ability whose source left the battlefield
/// reads the keywords it last had, granted ones included: Mogg Fanatic wearing
/// Basilisk Collar, sacrificed to ping a Grizzly Bears, kills it and gains 1.
#[test]
fn cr_113_7a_a_sacrificed_sources_granted_keywords_count() {
    let mut g = two_player_game();
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.clear_sickness(fanatic);
    let collar = g.add_card_to_battlefield(0, catalog::basilisk_collar());
    g.battlefield_find_mut(collar).unwrap().attached_to = Some(fanatic);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[0].life;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fanatic,
        ability_index: 0,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "deathtouch");
    assert_eq!(g.players[0].life, life + 1, "lifelink");
}

/// Casts `id` for its alternative cost without resolving it, copies the spell
/// once, and drains: the copy resolves first.
fn alt_then_copy(g: &mut GameState, id: CardId) {
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("alternative cast");
    let mut ctx = EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(id)];
    g.resolve_effect(&Effect::CopySpell { what: Selector::Target(0), count: crabomination::effect::Value::ONE }, &ctx)
        .expect("copy");
    drain_stack(g);
}

fn named(g: &GameState, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == name).count()
}

/// CR 707.10 / 702.74a — a copy copies the alternative cost: the token a
/// copied evoked Mulldrifter becomes is sacrificed too.
#[test]
fn cr_707_10_a_copied_evoked_spell_is_evoked() {
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::mulldrifter());
    mana(&mut g, Color::Blue, 1, 2);
    alt_then_copy(&mut g, id);
    assert_eq!(named(&g, "Mulldrifter"), 0, "card and token both sacrificed");
}

/// CR 707.10 / 702.109a — and a copied dashed spell's token has haste and
/// leaves at the end step.
#[test]
fn cr_707_10_a_copied_dashed_spell_is_dashed() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::screamreach_brawler());
    mana(&mut g, Color::Red, 1, 1);
    alt_then_copy(&mut g, id);
    assert_eq!(named(&g, "Screamreach Brawler"), 2);
    end_step(&mut g);
    assert_eq!(named(&g, "Screamreach Brawler"), 0, "both return (the token ceases to exist)");
}
