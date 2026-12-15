//! The hundred-twenty-third Commander run: CR 602.2 — equip, fortify and
//! reconfigure are activated abilities that use the stack; they attach as
//! they resolve, and an illegal target by then does nothing (CR 608.2b).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, StackItem, TurnStep};
use crabomination::game::*;

fn main_phase(g: &mut GameState, seat: usize) {
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
}

fn equip(g: &mut GameState, equipment: CardId, target: CardId) {
    g.perform_action(GameAction::Equip { equipment, target }).expect("equip");
}

fn attached(g: &GameState, id: CardId) -> Option<CardId> {
    g.battlefield_find(id).and_then(|c| c.attached_to)
}

fn activated_on_stack(g: &GameState, source: CardId) -> usize {
    g.stack.iter().filter(|it| matches!(it, StackItem::Trigger { source: s, activated: true, .. } if *s == source)).count()
}

/// CR 602.2a / 702.6a — "Equip [cost]" is an activated ability: paid, it goes
/// on the stack and the Equipment attaches only as it resolves.
#[test]
fn cr_602_2a_equip_uses_the_stack() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    assert_eq!(g.players[0].mana_pool.total(), 0, "the cost is paid at activation");
    assert_eq!(attached(&g, sword), None);
    assert_eq!(activated_on_stack(&g, sword), 1);
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), Some(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
}

/// CR 608.2b — the equip's only target died in response: the ability does
/// nothing and the Equipment stays on its old host.
#[test]
fn cr_608_2b_equip_does_nothing_if_its_target_died() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(old);
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.remove_to_graveyard_with_triggers(bear);
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), Some(old));
}

/// CR 608.2b / 702.6a — "target creature you control" is re-checked: a
/// target stolen in response is illegal, and the Equipment doesn't move.
#[test]
fn cr_608_2b_equip_target_stolen_in_response_is_illegal() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), None);
}

/// CR 400.7 / 608.2b — an Equipment that left the battlefield before its
/// equip resolved attaches nothing; the creature is untouched.
#[test]
fn cr_608_2b_equip_from_a_departed_equipment_does_nothing() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.remove_to_graveyard_with_triggers(sword);
    drain_stack(&mut g);
    assert!(g.battlefield_find(sword).is_none());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2);
}

/// CR 702.188a (valiant) / 115.1 — an equip ability targets: the creature it
/// targets became the target of an ability its controller controls, so
/// Heartfire Hero's valiant counter lands — once, the first time each turn.
#[test]
fn valiant_hears_an_equip_targeting_it() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let hero = g.add_card_to_battlefield(0, catalog::heartfire_hero());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, hero);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(hero).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(attached(&g, sword), Some(hero));
}

/// CR 702.71a — fortify is equip's land twin: on the stack, then attached.
#[test]
fn cr_702_71a_fortify_uses_the_stack() {
    let mut g = two_player_game();
    let garrison = g.add_card_to_battlefield(0, catalog::darksteel_garrison());
    let land = g.add_card_to_battlefield(0, catalog::plains());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(3);
    equip(&mut g, garrison, land);
    assert_eq!(attached(&g, garrison), None);
    drain_stack(&mut g);
    assert_eq!(attached(&g, garrison), Some(land));
}

/// CR 702.151a — both reconfigure abilities use the stack: the attach waits
/// for resolution (it is still a creature meanwhile), and so does the
/// unattach.
#[test]
fn cr_702_151a_reconfigure_attach_and_unattach_use_the_stack() {
    let mut g = two_player_game();
    let sash = g.add_card_to_battlefield(0, catalog::lion_sash());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Reconfigure { equipment: sash, target: Some(bear) }).expect("reconfigure");
    assert_eq!(attached(&g, sash), None);
    assert!(g.computed_permanent(sash).is_some_and(|c| c.card_types().contains(&crabomination::card::CardType::Creature)), "still a creature on the stack");
    drain_stack(&mut g);
    assert_eq!(attached(&g, sash), Some(bear));
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Reconfigure { equipment: sash, target: None }).expect("unattach");
    assert_eq!(attached(&g, sash), Some(bear));
    drain_stack(&mut g);
    assert_eq!(attached(&g, sash), None);
}

/// CR 702.6e / 307.5 — equip is sorcery-speed: with its own equip on the
/// stack, the stack isn't empty, so a second activation is refused.
#[test]
fn cr_702_6e_a_second_equip_waits_for_an_empty_stack() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(2);
    equip(&mut g, sword, bear);
    assert!(matches!(
        g.perform_action(GameAction::Equip { equipment: sword, target: other }),
        Err(GameError::SorcerySpeedOnly)
    ));
}

