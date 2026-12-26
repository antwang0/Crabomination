//! The last of the unseated rulings, read against their cards: what each card got wrong.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::game::effects::EntityRef;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn hurt(g: &mut GameState, whom: EntityRef, n: u32, by: crabomination::card::CardId) {
    let mut events = Vec::new();
    g.deal_damage_to_from(whom, n, Some(by), &mut events);
    settle(g);
}

/// Ertai's Trickery counters a kicked spell, and only that.
#[test]
fn ertais_trickery_counters_the_kicked() {
    for kicked in [false, true] {
        let mut g = pod(2);
        flood(&mut g, 0);
        let id = hand(&mut g, 0, catalog::kavu_titan());
        let cast = if kicked {
            GameAction::CastSpellKicked { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }
        };
        g.priority.player_with_priority = 0;
        g.perform_action(cast).unwrap();
        cast_by(&mut g, 1, catalog::ertais_trickery(), &[perm(id)]);
        assert_eq!(in_graveyard(&g, 0, id), kicked);
    }
}

/// Bloodfire Infusion deals the damage itself: its host's lifelink is no part of it.
#[test]
fn bloodfire_infusion_is_the_source() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::vampire_nighthawk());
    ready(&mut g, 1, catalog::hill_giant());
    let aura = cast(&mut g, catalog::bloodfire_infusion(), &[perm(host)]);
    let before = life(&g, 0);
    assert!(activate(&mut g, aura, 0, &[]));
    assert!(!on_board(&g, host));
    assert_eq!(life(&g, 0), before);
}

/// Rapid Fire gives rampage only to what has none.
#[test]
fn rapid_fire_adds_no_second_rampage() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::craw_giant());
    let mut other = catalog::grizzly_bears();
    other.keywords.push(Keyword::Rampage(1));
    let other = ready(&mut g, 0, other);
    for id in [beast, other] {
        let before = has(&g, id, Keyword::Rampage(2));
        g.step = TurnStep::BeginCombat;
        cast(&mut g, catalog::rapid_fire(), &[perm(id)]);
        assert_eq!((has(&g, id, Keyword::Rampage(2)), has(&g, id, Keyword::FirstStrike)), (before, true));
    }
}

/// Goblin Pyromancer's end step takes every Goblin, creature or not.
#[test]
fn goblin_pyromancer_destroys_kindred_goblins() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::goblin_pyromancer());
    let shenanigans = ready(&mut g, 1, catalog::boggart_shenanigans());
    end_step(&mut g, 0);
    assert!(!on_board(&g, shenanigans));
}

/// Shadowbane covers its caster and their creatures, not a planeswalker.
#[test]
fn shadowbane_leaves_a_planeswalker_out() {
    let mut g = pod(2);
    let source = ready(&mut g, 1, catalog::hill_giant());
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 5);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::shadowbane(), &[]);
    hurt(&mut g, EntityRef::Permanent(jace), 2, source);
    assert_eq!(count(&g, jace, crabomination::card::CounterType::Loyalty), 3);
    hurt(&mut g, EntityRef::Permanent(bear), 2, source);
    assert!(on_board(&g, bear), "the shield was still whole");
}

/// CR 615.12 / 614.9 — "destroy that creature instead" and "is dealt to … instead" replace; they
/// prevent nothing, so damage that can't be prevented doesn't stop them.
#[test]
fn cr_615_12_replacements_still_apply() {
    let mut g = pod(2);
    let cultist = ready(&mut g, 0, catalog::kill_suit_cultist());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(activate(&mut g, cultist, 0, &[perm(wall)]));
    g.damage_cant_be_prevented_this_turn = true;
    let source = ready(&mut g, 0, catalog::grizzly_bears());
    hurt(&mut g, EntityRef::Permanent(wall), 1, source);
    assert!(!on_board(&g, wall));
}

/// Malignant Growth hits for the cards drawn, not for the counters.
#[test]
fn malignant_growth_counts_the_cards_drawn() {
    let mut g = pod(2);
    let growth = ready(&mut g, 0, catalog::malignant_growth());
    put(&mut g, growth, crabomination::card::CounterType::Growth, 3);
    ready(&mut g, 0, catalog::narset_parter_of_veils());
    let before = life(&g, 1);
    begin(&mut g, 1, TurnStep::Draw);
    drain_stack(&mut g);
    assert!(before - life(&g, 1) <= 1);
}

/// Ceaseless Searblades counts an Elemental sacrificed as the cost.
#[test]
fn ceaseless_searblades_sees_a_sacrificed_elemental() {
    let mut g = pod(2);
    let blades = ready(&mut g, 0, catalog::ceaseless_searblades());
    let mage = ready(&mut g, 0, catalog::fulminator_mage());
    let land = ready(&mut g, 1, catalog::maze_of_ith());
    let before = pt(&g, blades).0;
    assert!(activate(&mut g, mage, 0, &[perm(land)]));
    assert_eq!(pt(&g, blades).0, before + 1);
}

/// CR 511 — a "destroy at end of combat" made after combat waits for the next one.
#[test]
fn lowland_basilisk_waits_for_the_next_combat() {
    let mut g = pod(2);
    let basilisk = ready(&mut g, 0, catalog::lowland_basilisk());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    until(&mut g, 0, TurnStep::PostCombatMain);
    let mut events = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(wall), 1, Some(basilisk), &mut events);
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert!(on_board(&g, wall));
    until(&mut g, 1, TurnStep::PostCombatMain);
    assert!(!on_board(&g, wall));
}

/// Ordinary Pony blinks what you cast this turn; not what it blinked this turn.
#[test]
fn ordinary_pony_takes_a_fresh_creature_once() {
    let mut g = pod(2);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    let pony = ready(&mut g, 0, catalog::ordinary_pony());
    let crabomination::effect::Effect::MayDo { body, .. } = &catalog::ordinary_pony().triggered_abilities[0].effect else {
        panic!("a may");
    };
    let mark = body.primary_target_filter().unwrap().clone();
    let ok = |g: &GameState| g.evaluate_requirement_static(&mark, &Target::Permanent(bear), 0, Some(pony));
    assert!(ok(&g));
    let ctx = crabomination::game::effects::EffectContext::for_ability(pony, 0, Some(perm(bear)));
    g.resolve_effect(body, &ctx).unwrap();
    assert!(on_board(&g, bear) && !ok(&g));
}

/// Nissa, Nature's Artisan's lands enter untapped.
#[test]
fn nissa_natures_artisan_untapped_lands() {
    let mut g = pod(2);
    let nissa = walker(&mut g, 0, catalog::nissa_natures_artisan(), 5);
    let land = on_top(&mut g, 0, catalog::forest());
    assert!(loyalty(&mut g, nissa, 1, None));
    assert!(on_board(&g, land) && !tapped(&g, land));
}

/// Glyph of Life pays its caster, whoever has the Wall, even as the Wall dies of it.
#[test]
fn glyph_of_life_pays_the_caster() {
    let mut g = pod(3);
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    let giant = ready(&mut g, 0, catalog::craw_wurm());
    assert!(attack(&mut g, giant, 1));
    assert!(block(&mut g, &[(wall, giant)]));
    cast_by(&mut g, 2, catalog::glyph_of_life(), &[perm(wall)]);
    let before = [life(&g, 1), life(&g, 2)];
    combat(&mut g);
    assert_eq!([life(&g, 1), life(&g, 2)], [before[0], before[1] + 6]);
}

/// Buried Ogre starts in the graveyard out of the deck, for 1 life.
#[test]
fn buried_ogre_starts_buried() {
    let mut g = pod(2);
    let ogre = g.add_card_to_library(0, catalog::buried_ogre());
    let (before, held) = (life(&g, 0), cards(&g, 0));
    g.fire_start_of_game_effects();
    assert!(in_graveyard(&g, 0, ogre));
    assert_eq!((life(&g, 0), cards(&g, 0)), (before - 1, held));
}

/// Strutting Turkey: a card with augment and no host to join stays exiled.
#[test]
fn strutting_turkey_exiles_a_lone_augment() {
    let mut g = pod(2);
    let part = bury(&mut g, 0, catalog::humming());
    let effect = catalog::strutting_turkey().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_ability(part, 0, Some(Target::Permanent(part)));
    g.resolve_effect(&effect, &ctx).unwrap();
    assert!(exiled(&g, part));
}

/// Slaughter Games targets an opponent; Memoricide any player.
#[test]
fn slaughter_games_targets_an_opponent() {
    let g = pod(3);
    let me = [Target::Player(0)];
    assert!(!legal(&g, catalog::slaughter_games(), &me) && legal(&g, catalog::memoricide(), &me));
    assert!(legal(&g, catalog::slaughter_games(), &[Target::Player(2)]));
}
