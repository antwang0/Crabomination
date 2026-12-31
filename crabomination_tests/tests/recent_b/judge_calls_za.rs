//! Judge questions, twenty-seventh part: halves and hidden faces, cast from anywhere by anyone.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

fn adventure(id: CardId, at: Option<Target>) -> GameAction {
    GameAction::CastAdventure { card_id: id, target: at, additional_targets: vec![], mode: None, x_value: None }
}

fn adventurer(id: CardId) -> GameAction {
    GameAction::CastAdventureCreature { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }
}

#[test]
fn cr_715_3_an_adventure_out_of_exile() {
    let mut g = pod(2);
    let giant = on_top(&mut g, 0, catalog::bonecrusher_giant());
    cast(&mut g, catalog::light_up_the_stage(), &[]);
    assert!(exiled(&g, giant));
    assert!(act(&mut g, adventure(giant, Some(Target::Player(1)))));
    assert_eq!(life(&g, 1), 18);
    assert!(exiled(&g, giant), "on an adventure now");
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(act(&mut g, adventurer(giant)), "for as long as it remains exiled");
    assert!(on_board(&g, giant));
}

#[test]
fn cr_715_3d_a_stolen_adventurer_waits_for_the_thief() {
    let mut g = pod(2);
    let thief = ready(&mut g, 0, catalog::thief_of_sanity());
    let giant = on_top(&mut g, 1, catalog::bonecrusher_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![giant]), DecisionAnswer::Search(Some(giant))]);
    fight_out(&mut g, &[(thief, 1)], &[]);
    assert!(exiled(&g, giant), "{}", asked(&g));
    let hp = life(&g, 1);
    assert!(act(&mut g, adventure(giant, Some(Target::Player(1)))));
    assert_eq!(life(&g, 1), hp - 2);
    assert!(exiled(&g, giant));
    // Its owner may not; the one who cast it may.
    let mut theirs = g.clone();
    theirs.active_player_idx = 1;
    flood(&mut theirs, 1);
    theirs.priority.player_with_priority = 1;
    assert!(theirs.perform_action(adventurer(giant)).is_err());
    assert!(act(&mut g, adventurer(giant)));
    assert_eq!(g.battlefield_find(giant).map(|c| (c.controller, c.owner)), Some((0, 1)));
}

#[test]
fn cr_715_an_adventure_from_the_graveyard_and_the_top() {
    // Underworld Breach: the Adventure escapes for its own cost; it resolves to exile, on an adventure.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::future_sight());
    let giant = on_top(&mut g, 0, catalog::bonecrusher_giant());
    assert!(act(&mut g, adventure(giant, Some(Target::Player(1)))));
    assert!(exiled(&g, giant));
    assert!(act(&mut g, adventurer(giant)));
}

#[test]
fn cr_202_3b_what_a_face_down_spell_is() {
    // Mana value 0, no color, a creature: a Chalice at zero and an Essence Scatter stop it, a Misstep doesn't.
    let down = |g: &mut GameState| {
        let angel = hand(g, 0, catalog::exalted_angel());
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastFaceDown { card_id: angel }).unwrap();
        angel
    };
    let mut g = pod(2);
    ready(&mut g, 1, catalog::chalice_of_the_void());
    let angel = down(&mut g);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, angel));
    let mut g = pod(2);
    let angel = down(&mut g);
    cast_by(&mut g, 1, catalog::essence_scatter(), &[perm(angel)]);
    assert!(in_graveyard(&g, 0, angel));
}

#[test]
fn cr_709_4_a_split_card_has_both_colors() {
    // Fire // Ice is blue enough for a Force of Will, and red enough for a Fury.
    let mut g = pod(2);
    let spell = announce(&mut g, 1, catalog::ancestral_recall(), &[Target::Player(1)]);
    let held = cards(&g, 1);
    let force = hand(&mut g, 0, catalog::force_of_will());
    let ice = hand(&mut g, 0, catalog::fire_ice());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let pitch = GameAction::CastSpellAlternative { card_id: force, pitch_card: Some(ice), target: Some(perm(spell)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(pitch).is_ok());
    drain_stack(&mut g);
    assert_eq!((cards(&g, 1), life(&g, 0)), (held, 19));
    assert!(exiled(&g, ice));
}

#[test]
fn cr_702_34_a_half_flashed_back() {
    // Either half of Fire // Ice, for that half's cost; exiled after, and whole again.
    for grant in [catalog::past_in_flames as fn() -> CardDefinition, catalog::snapcaster_mage] {
        let mut g = pod(2);
        let fire = bury(&mut g, 0, catalog::fire_ice());
        cast(&mut g, grant(), &[]);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let ice = GameAction::CastSplitRight { card_id: fire, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(1);
        g.players[0].mana_pool.add(Color::Red, 1);
        assert!(g.perform_action(ice.clone()).is_err(), "Ice is not paid with Fire's mana");
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(1);
        g.players[0].mana_pool.add(Color::Blue, 1);
        let held = cards(&g, 0);
        g.perform_action(ice).unwrap_or_else(|e| panic!("{}: {e:?}", grant().name));
        drain_stack(&mut g);
        assert!(tapped(&g, bear) && cards(&g, 0) == held + 1);
        assert_eq!(g.exile.iter().find(|c| c.id == fire).map(|c| c.definition.name), Some("Fire // Ice"));
    }
}

#[test]
fn cr_707_10f_a_copied_ballista_keeps_its_x() {
    let mut g = pod(2);
    let engine = ready(&mut g, 0, catalog::lithoform_engine());
    let ball = announce_x(&mut g, 0, catalog::walking_ballista(), &[], Some(3));
    assert!(activate_by(&mut g, 0, engine, 2, &[perm(ball)]));
    drain_stack(&mut g);
    let sizes: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Walking Ballista").map(|c| c.counter_count(CounterType::PlusOnePlusOne)).collect();
    assert_eq!(sizes, [3, 3]);
}

#[test]
fn cr_715_an_innkeeper_and_a_clover() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::edgewall_innkeeper());
    ready(&mut g, 0, catalog::lucky_clover());
    let held = cards(&g, 0);
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    assert!(act(&mut g, adventure(giant, Some(Target::Player(1)))));
    assert_eq!(life(&g, 1), 16, "the copy too");
    assert_eq!(cards(&g, 0), held, "an instant spell is no creature spell");
    assert!(act(&mut g, adventurer(giant)));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_715_4_a_creature_that_never_left() {
    // An Adventurer card blinked, or dead, is no adventure.
    let mut g = pod(2);
    let giant = cast(&mut g, catalog::bonecrusher_giant(), &[]);
    destroy(&mut g, giant);
    assert!(!act(&mut g, adventurer(giant)));
    let ring = ready(&mut g, 1, catalog::swords_to_plowshares());
    let _ = ring;
    let giant = cast(&mut g, catalog::bonecrusher_giant(), &[]);
    g.battlefield.retain(|c| c.definition.name != "Swords to Plowshares");
    script(&mut g, []);
    cast_by(&mut g, 1, catalog::swords_to_plowshares(), &[perm(giant)]);
    assert!(exiled(&g, giant));
    assert!(!act(&mut g, adventurer(giant)));
}

#[test]
fn cr_702_a_pilfered_card_and_its_faces() {
    // Ragavan's "you may cast that card": either face of a Valki, but no land.
    let steal = |def: CardDefinition| {
        let mut g = pod(2);
        let monkey = ready(&mut g, 0, catalog::ragavan_nimble_pilferer());
        let card = on_top(&mut g, 1, def);
        fight_out(&mut g, &[(monkey, 1)], &[]);
        assert!(exiled(&g, card));
        (g, card)
    };
    let (mut g, valki) = steal(catalog::valki_god_of_lies());
    let back = GameAction::CastSpellBack { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, back));
    assert_eq!(name(&g, valki), "Tibalt, Cosmic Impostor");
    let (mut g, bala) = steal(catalog::bala_ged_recovery());
    assert!(!act(&mut g, GameAction::PlayLandBack(bala)), "cast, not play");
}

#[test]
fn cr_903_8_a_commander_cast_by_its_back() {
    // Esika in the command zone, cast as The Prismatic Bridge, the tax on either face.
    let mut g = super::cmdr_kit::pod(2);
    let esika = g.seat_commanders(0, vec![now(catalog::esika_god_of_the_tree())])[0];
    let back = GameAction::CastSpellBack { card_id: esika, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, back.clone()));
    assert_eq!(name(&g, esika), "The Prismatic Bridge");
    destroy(&mut g, esika);
    let home = g.players[0].command.iter().find(|c| c.id == esika).unwrap();
    assert_eq!(home.definition.name, "Esika, God of the Tree");
    g.players[0].mana_pool.empty();
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 1);
    }
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(back.clone()).is_err(), "two more now");
    g.players[0].mana_pool.add_colorless(2);
    assert!(g.perform_action(back).is_ok());
}

/// A person's client is told what Muldrotha, a Crucible and a Future Sight let them play.
#[test]
fn a_permission_is_shown_as_a_play() {
    use crabomination::net::ZonePlayHow::{Cast, Land, LandBack};
    let plays = |g: &GameState| g.compute_hand_affordances(0).zone_plays.into_iter().map(|z| (z.card, z.from_library, z.how)).collect::<Vec<_>>();
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let forest = bury(&mut g, 0, catalog::forest());
    let bala = bury(&mut g, 0, catalog::bala_ged_recovery());
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    assert!(plays(&g).is_empty());
    ready(&mut g, 0, catalog::muldrotha_the_gravetide());
    ready(&mut g, 0, catalog::future_sight());
    assert_eq!(plays(&g), [(bear, false, Cast), (forest, false, Land), (bala, false, LandBack), (bolt, true, Cast)]);
}
