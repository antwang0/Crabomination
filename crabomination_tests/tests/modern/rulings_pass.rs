//! Seated cards held to their Scryfall rulings (the rulings pass over pod seat
//! ranks 301-450). Each test names the ruling or Oracle line it pins.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::mana::Color;
use crabomination::TurnStep;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn activate(g: &mut GameState, card_id: CardId, ability_index: usize, target: Option<Target>) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::ActivateAbility {
        card_id,
        ability_index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
}

/// Ghostly Flicker: "return those cards to the battlefield under your control"
/// — a stolen creature blinked stays yours.
#[test]
fn ghostly_flicker_keeps_stolen_permanents() {
    let mut g = main_phase();
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let mine = g.add_card_to_battlefield(0, catalog::hill_giant());
    let spell = g.add_card_to_hand(0, catalog::ghostly_flicker());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(stolen)),
        additional_targets: vec![Target::Permanent(mine)],
        mode: None,
        x_value: None,
    })
    .expect("Ghostly Flicker");
    drain_stack(&mut g);
    let bear = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").expect("back");
    assert_eq!((bear.owner, bear.controller), (1, 0));
}

/// Scrap Trawler: "or another artifact you control is put into a graveyard"
/// — a noncreature artifact (Mind Stone) dying returns a lesser one.
#[test]
fn scrap_trawler_sees_a_noncreature_artifact_die() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::scrap_trawler());
    let stone = g.add_card_to_battlefield(0, catalog::mind_stone());
    let thopter = g.add_card_to_graveyard(0, catalog::ornithopter());
    let mut ev = Vec::new();
    g.destroy_permanent(stone, false, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == thopter), "Ornithopter (MV 0) returned");
}

/// Mystic Forge: you "cast" artifact and colorless spells from the top — never
/// play a land from there (2019-07-12 ruling).
#[test]
fn mystic_forge_does_not_play_lands_from_the_top() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::mystic_forge());
    let land = g.add_card_to_library(0, catalog::seat_of_the_synod());
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(land), "on top");
    assert!(g.perform_action(GameAction::PlayLand(land)).is_err());
}

/// Valakut: CR 603.4 — rechecked on resolution (2009-10-01 ruling): with a
/// Mountain gone in response, no damage.
#[test]
fn valakut_rechecks_its_mountains_on_resolution() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::valakut_the_molten_pinnacle());
    let first = g.add_card_to_battlefield(0, catalog::mountain());
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let sixth = g.add_card_to_battlefield(0, catalog::mountain());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: sixth }]);
    assert_eq!(g.stack.len(), 1, "six Mountains as it entered");
    let mut ev = Vec::new();
    g.destroy_permanent(first, false, &mut ev);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20, "five Mountains on resolution");
}

/// Grand Abolisher locks abilities of creatures — an animated Mutavault is
/// one (computed type, not the printed land).
#[test]
fn grand_abolisher_locks_an_animated_manland() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::grand_abolisher());
    let vault = g.add_card_to_battlefield(1, catalog::mutavault());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add_colorless(1);
    activate(&mut g, vault, 1, None).expect("a land's ability is not locked");
    drain_stack(&mut g);
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add_colorless(1);
    assert!(activate(&mut g, vault, 1, None).is_err(), "now a creature's");
}

/// Underworld Breach: a card with no mana cost has an unpayable escape cost
/// (2020-01-24 ruling).
#[test]
fn underworld_breach_cannot_escape_a_card_without_a_mana_cost() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::underworld_breach());
    let vision = g.add_card_to_graveyard(0, catalog::ancestral_vision());
    let fodder: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    assert!(g
        .perform_action(GameAction::CastEscape {
            card_id: vision,
            exile_cards: fodder,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err());
}

/// Mangara of Corondor: gone before resolution, the target is still exiled and
/// Mangara isn't exiled from the zone it's in (2021-03-19 ruling).
#[test]
fn mangara_left_in_response_stays_in_the_graveyard() {
    let mut g = main_phase();
    let mangara = g.add_card_to_battlefield(0, catalog::mangara_of_corondor());
    g.clear_sickness(mangara);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    activate(&mut g, mangara, 0, Some(Target::Permanent(bear))).expect("tap");
    let mut ev = Vec::new();
    g.destroy_permanent(mangara, false, &mut ev);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the target is exiled");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == mangara), "Mangara stays put");
}

/// Mystical Tutor: "then shuffle and put that card on top" — one action
/// (2016-06-08 ruling): the rest of the library is shuffled.
#[test]
fn mystical_tutor_shuffles_before_topping() {
    let mut g = main_phase();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::hill_giant());
    }
    let before: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).filter(|id| *id != bolt).collect();
    let tutor = g.add_card_to_hand(0, catalog::mystical_tutor());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell { card_id: tutor, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Mystical Tutor");
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(bolt), "on top");
    let after: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).filter(|id| *id != bolt).collect();
    assert_ne!(before, after, "the rest was shuffled");
}

/// Archivist of Oghma: "whenever an opponent searches THEIR library" — your
/// Bribery searching the Archivist's controller's library triggers nothing
/// (2022-06-10 ruling); your Demonic Tutor does.
#[test]
fn archivist_of_oghma_ignores_a_search_of_another_library() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::archivist_of_oghma());
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::grizzly_bears());
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let hand = g.players[1].hand.len();
    let bribery = g.add_card_to_hand(0, catalog::bribery());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: bribery, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Bribery");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Grizzly Bears"), "Bribery found a creature");
    assert_eq!(g.players[1].hand.len(), hand, "no trigger");
    let tutor = g.add_card_to_hand(0, catalog::demonic_tutor());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: tutor, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Demonic Tutor");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand + 1, "an opponent searched their own library");
}

/// CR 603.4 — an intervening "if" kept only in the trigger's filter is still
/// checked on resolution (`shortcut::recheck_filter`): Bloodhall Priest enters
/// with an empty hand, a card arrives in response, no damage.
#[test]
fn bloodhall_priest_rechecks_an_empty_hand_on_resolution() {
    let mut g = main_phase();
    g.players[0].hand.clear();
    let priest = g.add_card_to_hand(0, catalog::bloodhall_priest());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: priest, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Bloodhall Priest");
    g.resolve_top_of_stack().expect("the Priest resolves");
    assert_eq!(g.stack.len(), 1, "empty hand as it entered");
    g.add_card_to_hand(0, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 20), "a card in hand on resolution");
}
