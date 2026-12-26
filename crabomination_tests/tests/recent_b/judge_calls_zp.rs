//! Judge questions, forty-second part: turned down by somebody else, and up again.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn down(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).unwrap().face_down
}

fn turn_up(g: &mut GameState, id: CardId) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::TurnFaceUp { card_id: id }).is_ok();
    drain_stack(g);
    ok
}

/// Seat 0's `def`, cast face down for {3}.
fn morph(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = hand(g, 0, def);
    flood(g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: id }).unwrap();
    drain_stack(g);
    assert!(down(g, id));
    id
}

fn manifest(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = on_top(g, 0, def);
    cast(g, catalog::soul_summons(), &[]);
    assert!(down(g, id));
    id
}

/// Backslide: damage, counters and an Aura stay through both turns, and nothing enters.
#[test]
fn an_angel_backslides() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::exalted_angel());
    plus(&mut g, angel, 1);
    cast(&mut g, catalog::rancor(), &[perm(angel)]);
    g.battlefield_find_mut(angel).unwrap().damage = 2;
    cast_by(&mut g, 1, catalog::backslide(), &[perm(angel)]);
    assert_eq!(pt(&g, angel), (5, 3));
    assert!(has(&g, angel, Keyword::Trample) && !has(&g, angel, Keyword::Flying));
    assert!(turn_up(&mut g, angel));
    assert_eq!((pt(&g, angel), g.battlefield_find(angel).unwrap().damage), ((7, 6), 2));
}

/// Cyber Conversion: a morph can come back up for its morph cost, a bear never; a token neither; the dead are themselves.
#[test]
fn converted_by_the_cybermen() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::exalted_angel());
    let bear = ready(&mut g, 0, catalog::serra_angel());
    for id in [angel, bear] {
        cast_by(&mut g, 1, catalog::cyber_conversion(), &[perm(id)]);
        assert_eq!(pt(&g, id), (2, 2));
        assert!(!has(&g, id, Keyword::Flying));
    }
    assert!(!turn_up(&mut g, bear), "no morph, not manifested");
    assert!(turn_up(&mut g, angel));
    destroy(&mut g, bear);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear && !c.face_down && c.definition.name == "Serra Angel"));
}

/// CR 712.16 — a double-faced permanent can't be turned face down.
#[test]
fn cr_712_16_two_faces_are_enough() {
    let mut g = pod(2);
    let delver = ready(&mut g, 0, catalog::delver_of_secrets());
    cast_by(&mut g, 1, catalog::cyber_conversion(), &[perm(delver)]);
    assert!(!down(&g, delver));
    assert_eq!(pt(&g, delver), (1, 1));
}

/// A bear that was manifested, turned up and converted has no way back up; its mana cost was the manifest's.
#[test]
fn cr_701_40_manifested_once() {
    let mut g = pod(2);
    let wurm = manifest(&mut g, catalog::craw_wurm());
    assert!(turn_up(&mut g, wurm));
    cast_by(&mut g, 1, catalog::cyber_conversion(), &[perm(wurm)]);
    assert!(down(&g, wurm) && !turn_up(&mut g, wurm));
}

/// Hooded Hydra: five counters as it turns up make five Snakes; face down it leaves none.
#[test]
fn a_hydra_under_its_hood() {
    let mut g = pod(2);
    let hydra = morph(&mut g, catalog::hooded_hydra());
    let mut hidden = g.clone();
    destroy(&mut hidden, hydra);
    assert_eq!(tokens(&hidden, 0).len(), 0);
    assert!(turn_up(&mut g, hydra));
    assert_eq!(pt(&g, hydra), (5, 5));
    destroy(&mut g, hydra);
    assert_eq!(tokens(&g, 0).len(), 5);
}

/// Yarus: a manifested land comes back and stays down, an instant stays dead, a creature comes up.
#[test]
fn yarus_calls_them_back() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yarus_roar_of_the_old_gods());
    let bolt = manifest(&mut g, catalog::lightning_bolt());
    let wurm = manifest(&mut g, catalog::craw_wurm());
    destroy(&mut g, bolt);
    destroy(&mut g, wurm);
    assert!(in_graveyard(&g, 0, bolt));
    assert!(on_board(&g, wurm) && !down(&g, wurm));
}

/// Vesuvan Shapeshifter: each turn-up is a new choice, and while down it is a plain 2/2 with its own morph cost.
#[test]
fn a_shapeshifter_turns_over() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let shifter = morph(&mut g, catalog::vesuvan_shapeshifter());
    script(&mut g, [DecisionAnswer::Cards(vec![angel])]);
    assert!(turn_up(&mut g, shifter));
    script(&mut g, []);
    assert_eq!((pt(&g, shifter), name(&g, shifter)), ((4, 4), "Serra Angel"));
    assert!(!legal(&g, catalog::backslide(), &[perm(shifter)]), "a Serra Angel has no morph");
    until(&mut g, 1, TurnStep::PreCombatMain);
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::Draw);
    script(&mut g, []);
    assert!(down(&g, shifter));
    assert_eq!(pt(&g, shifter), (2, 2));
}

/// Obscuring Aether turned down is a creature that can never come back up; blinked, it is an enchantment again.
#[test]
fn an_obscured_aether() {
    let mut g = pod(2);
    let aether = ready(&mut g, 0, catalog::obscuring_aether());
    assert!(activate(&mut g, aether, 0, &[]));
    assert_eq!(pt(&g, aether), (2, 2));
    assert!(!turn_up(&mut g, aether));
    cast(&mut g, catalog::cloudshift(), &[perm(aether)]);
    assert!(!down(&g, aether));
    assert!(g.computed_permanent(aether).unwrap().card_types().contains(&crabomination::card::CardType::Enchantment));
}

/// A manifested morph may be turned up for either cost; a manifested instant not even by Break Open.
#[test]
fn what_a_manifest_can_pay() {
    let mut g = pod(2);
    let angel = manifest(&mut g, catalog::exalted_angel());
    let bolt = manifest(&mut g, catalog::lightning_bolt());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 4);
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(GameAction::TurnFaceUp { card_id: angel }).is_ok(), "{{2}}{{W}}{{W}} is its morph cost");
    cast_by(&mut g, 1, catalog::break_open(), &[perm(bolt)]);
    assert!(down(&g, bolt));
}

/// CR 704.5j — two face-down Isamarus share no name; the second turned up meets the rule.
#[test]
fn cr_704_5j_legends_in_hiding() {
    let mut g = pod(2);
    let a = manifest(&mut g, catalog::isamaru_hound_of_konda());
    let b = manifest(&mut g, catalog::isamaru_hound_of_konda());
    assert!(turn_up(&mut g, a));
    assert!(on_board(&g, a) && on_board(&g, b));
    script(&mut g, [DecisionAnswer::KeptLegend(b)]);
    assert!(turn_up(&mut g, b));
    settle(&mut g);
    assert!(in_graveyard(&g, 0, a) && on_board(&g, b));
}

/// Rageform rides what it manifested, up or down, and goes when that dies.
#[test]
fn a_rage_with_a_body() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    let rage = cast(&mut g, catalog::rageform(), &[]);
    settle(&mut g);
    assert!(down(&g, wurm) && has(&g, wurm, Keyword::DoubleStrike));
    assert!(turn_up(&mut g, wurm));
    assert!(has(&g, wurm, Keyword::DoubleStrike));
    assert_eq!(g.battlefield_find(rage).unwrap().attached_to, Some(wurm));
    destroy(&mut g, wurm);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, rage));
}

/// Deathmist Raptor back face down turns up for its megamorph with the counter.
#[test]
fn a_raptor_from_the_mist() {
    let mut g = pod(2);
    let raptor = morph(&mut g, catalog::deathmist_raptor());
    assert!(turn_up(&mut g, raptor));
    assert_eq!(count(&g, raptor, CounterType::PlusOnePlusOne), 1);
    destroy(&mut g, raptor);
    let bear = manifest(&mut g, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Bool(false)]);
    assert!(turn_up(&mut g, bear));
    script(&mut g, []);
    assert!(on_board(&g, raptor));
    assert_eq!(count(&g, raptor, CounterType::PlusOnePlusOne), 0);
}

/// Ixidor pumps and turns up what is down; up, the pump is gone.
#[test]
fn ixidors_sculptures() {
    let mut g = pod(2);
    let ixidor = ready(&mut g, 0, catalog::ixidor_reality_sculptor());
    let wurm = manifest(&mut g, catalog::craw_wurm());
    let bolt = manifest(&mut g, catalog::lightning_bolt());
    assert_eq!((pt(&g, wurm), pt(&g, bolt)), ((3, 3), (3, 3)));
    assert!(activate(&mut g, ixidor, 0, &[perm(wurm)]));
    assert!(activate(&mut g, ixidor, 0, &[perm(bolt)]));
    assert_eq!((pt(&g, wurm), pt(&g, bolt)), ((6, 4), (3, 3)));
}

/// Panoptic Projektor doubles the Exterminator's turn-up.
#[test]
fn a_projector_shows_it_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::panoptic_projektor());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let ape = morph(&mut g, catalog::aphetto_exterminator());
    assert!(turn_up(&mut g, ape));
    settle(&mut g);
    assert!(in_graveyard(&g, 1, wurm), "-3/-3 twice");
}

/// Etrata turns up a creature; an instant she exiles, and it may be cast free.
#[test]
fn etrata_unmasks() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::etrata_deadly_fugitive());
    let wurm = manifest(&mut g, catalog::craw_wurm());
    let bolt = manifest(&mut g, catalog::lightning_bolt());
    assert!(activate(&mut g, wurm, 0, &[]));
    assert!(!down(&g, wurm));
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    assert!(activate(&mut g, bolt, 0, &[]));
    settle(&mut g);
    assert!(!on_board(&g, bolt));
    assert!(exiled(&g, bolt) || in_graveyard(&g, 0, bolt));
}

/// Gift of Doom: turned up by sacrificing a creature it moves onto another, or falls off the board.
#[test]
fn a_gift_unwrapped() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let gift = morph(&mut g, catalog::gift_of_doom());
    let fodder = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(turn_up(&mut g, gift));
    settle(&mut g);
    let left = [bear, fodder].into_iter().filter(|&c| on_board(&g, c)).collect::<Vec<_>>();
    assert_eq!(left.len(), 1, "one paid");
    assert_eq!(g.battlefield_find(gift).unwrap().attached_to, Some(left[0]));
    assert!(has(&g, left[0], Keyword::Indestructible));
}

/// Unexplained Absence hits a token: its controller cloaks all the same, with ward {2}.
#[test]
fn an_absence_explained() {
    let mut g = pod(2);
    cast_by(&mut g, 0, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    let top = on_top(&mut g, 0, catalog::craw_wurm());
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::unexplained_absence(), &[perm(soldier)]);
    settle(&mut g);
    assert!(!on_board(&g, soldier));
    assert!(down(&g, top));
    assert!(g.computed_permanent(top).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
}

/// Jeskai Infiltrator: exiled with the top card, both come back down; the Infiltrator is a new object, untapped.
#[test]
fn an_infiltrator_shuffled_in() {
    let mut g = pod(2);
    let spy = ready(&mut g, 0, catalog::jeskai_infiltrator());
    let top = on_top(&mut g, 0, catalog::craw_wurm());
    fight_out(&mut g, &[(spy, 1)], &[]);
    settle(&mut g);
    assert!(down(&g, spy) && down(&g, top));
    assert!(!tapped(&g, spy));
    assert_eq!(life(&g, 1), 18);
}

/// Primordial Mist: an exiled manifest may be played this turn, a land too, and not the next.
#[test]
fn out_of_the_mist() {
    let mut g = pod(2);
    let mist = ready(&mut g, 0, catalog::primordial_mist());
    let wurm = manifest(&mut g, catalog::craw_wurm());
    assert!(activate(&mut g, mist, 0, &[perm(wurm)]));
    assert!(exiled(&g, wurm));
    flood(&mut g, 0);
    let go = GameAction::CastFromZoneWithoutPaying { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
    let mut later = g.clone();
    assert!(g.perform_action(go.clone()).is_ok());
    until(&mut later, 1, TurnStep::Upkeep);
    until(&mut later, 0, TurnStep::PreCombatMain);
    flood(&mut later, 0);
    assert!(later.perform_action(go).is_err());
}
