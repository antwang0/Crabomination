//! Whose side a seat nobody answers for aims at: found by `meta_sweep told`, each card's run read
//! for a gift to an opponent or a harm to its own (CR 601.2c, 603.3d).

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{StackItem, Target, TurnStep};
use crabomination::game::GameState;

use super::judge_kit::*;

/// Three seats, each with a Serra Angel and a Grizzly Bears.
fn board() -> GameState {
    let mut g = pod(3);
    for seat in 0..3 {
        ready(&mut g, seat, catalog::serra_angel());
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    g
}

fn owner(g: &GameState, t: &Target) -> Option<usize> {
    match t {
        Target::Permanent(id) => g.battlefield_find(*id).map(|c| c.controller),
        Target::Player(p) => Some(*p),
    }
}

/// Who has each target of `def`'s trigger as `def` enters for seat 0.
fn entry_aims(def: CardDefinition) -> Vec<Option<usize>> {
    let mut g = board();
    announce(&mut g, 0, now(def), &[]);
    g.resolve_top_of_stack().unwrap();
    aims(&g)
}

fn aims(g: &GameState) -> Vec<Option<usize>> {
    let mut out = vec![];
    for item in g.stack.iter() {
        if let StackItem::Trigger { target, additional_targets, .. } = item {
            out.extend(target.iter().chain(additional_targets.iter()).map(|t| owner(g, t)));
        }
    }
    out
}

/// A later slot of a trigger was filled from its controller's own side whatever it did.
#[test]
fn cr_603_3d_a_harmful_later_target_is_theirs() {
    let theirs = |who: &Option<usize>| who.is_some_and(|w| w != 0);
    let dragon = entry_aims(catalog::blue_dragon());
    assert_eq!(dragon.len(), 3, "{dragon:?}");
    assert!(dragon.iter().all(theirs), "{dragon:?}");
    let storvald = entry_aims(catalog::storvald_frost_giant_jarl());
    assert_eq!(storvald[0], Some(0), "7/7 for its own");
    assert!(theirs(&storvald[1]), "1/1 for theirs: {storvald:?}");

    let mut g = board();
    ready(&mut g, 0, catalog::boros_battleshaper());
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    let shaper = aims(&g);
    assert!(shaper.len() == 2 && shaper.iter().all(theirs), "{shaper:?}");
}

/// "Destroy up to one target planeswalker and up to one target artifact", with only its own to take.
#[test]
fn an_optional_harmful_slot_spares_its_own() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let sword = ready(&mut g, 0, catalog::sword_of_sinew_and_steel());
    assert!(equip(&mut g, sword, bear));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(on_board(&g, ring) && on_board(&g, sword));
}

/// "Target creature", and the only one is the source: a backup creature backs itself up before it
/// arms an opponent's, and a third counter goes back to one of its own.
#[test]
fn cr_702_165a_a_gift_goes_to_its_source_before_an_opponents() {
    let mut g = pod(3);
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    let cat = enters(&mut g, 0, catalog::conclave_sledge_captain());
    assert_eq!((count(&g, cat, CounterType::PlusOnePlusOne), count(&g, theirs, CounterType::PlusOnePlusOne)), (3, 0));
    assert!(entry_aims(catalog::conclave_sledge_captain()).iter().all(|w| *w == Some(0)));
    assert_eq!(entry_aims(catalog::questing_cosplayer()), [Some(0)]);
}

/// The target a headless seat's ability or spell is offered.
fn offered(g: &GameState, def: &CardDefinition, source: Option<CardId>) -> Option<usize> {
    let effect = match source {
        Some(_) => &def.activated_abilities[0].effect,
        None => &def.effect,
    };
    owner(g, &g.auto_targets_for_effect_all_slots_sourced(effect, 0, None, source).0?)
}

#[test]
fn a_gift_is_aimed_at_ones_own_and_a_burden_at_theirs() {
    let g = board();
    for def in [catalog::orcish_medicine(), catalog::planar_incision(), catalog::spaceshift()] {
        assert_eq!(offered(&g, &def, None), Some(0), "{}", def.name);
    }
    for (def, own) in [
        (catalog::natures_blessing(), true),
        (catalog::dwarven_armorer(), true),
        (catalog::wishmonger(), true),
        (catalog::enraging_licid(), true),
        (catalog::gliding_licid(), true),
        (catalog::transmogrifying_licid(), true),
        (catalog::nurturing_licid(), true),
        (catalog::calming_licid(), false),
        (catalog::stinging_licid(), false),
        (catalog::whipgrass_entangler(), false),
    ] {
        let mut g = board();
        let id = ready(&mut g, 0, def.clone());
        assert_eq!(offered(&g, &def, Some(id)) == Some(0), own, "{}", def.name);
    }
    let mut g = board();
    ready(&mut g, 0, catalog::eowyn_lady_of_rohan());
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    assert_eq!(aims(&g), [Some(0)]);
    assert!(!has(&g, g.battlefield[0].id, Keyword::FirstStrike));
}

/// "Except the first one they draw in each of their draw steps", when that draw is doubled: the
/// second card is heard, the first isn't. Both were, the count being two by then (CR 121.2, 614.11).
#[test]
fn cr_121_2_a_doubled_first_draw_is_one_draw_too_many() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::thought_reflection());
    ready(&mut g, 0, catalog::orcish_bowmasters());
    ready(&mut g, 0, catalog::xyris_the_writhing_storm());
    let leela = ready(&mut g, 0, catalog::leela_sevateem_warrior());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.players[1].hand.len(), 2);
    let army = of_name(&g, "Army");
    assert_eq!((army.len(), count(&g, army[0], CounterType::PlusOnePlusOne)), (1, 1));
    assert_eq!(of_name(&g, "Snake").len(), 1);
    assert_eq!(count(&g, leela, CounterType::PlusOnePlusOne), 1);
}

/// "Whenever you draw your first card during each of your draw steps" is the first of a doubled draw.
#[test]
fn wiretapping_hears_the_first_of_a_doubled_draw() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thought_reflection());
    let wire = ready(&mut g, 0, catalog::wiretapping());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let _ = wire;
    assert_eq!(g.players[0].hand.len(), 4, "two draws, doubled: {}", asked(&g));
}
