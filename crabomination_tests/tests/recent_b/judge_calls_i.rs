//! Judge questions, ninth part: things that leave before they arrive, names, sagas, thefts and adventures.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::{Color, SpendRestriction};

use super::cmdr_kit::*;

/// Seat `seat`'s cast, left on the stack.
fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, def);
    g.priority.player_with_priority = seat;
    let cast = GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    id
}

#[test]
fn cr_610_3_a_banished_token_is_gone() {
    let mut g = pod(2);
    resolve(&mut g, &crabomination::effect::shortcut::mint_treasures(1), CardId(0), 1);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    g.active_player_idx = 1;
    script(&mut g, [DecisionAnswer::Target(perm(soldier))]);
    let priest = enters(&mut g, 1, catalog::banisher_priest());
    drain_stack(&mut g);
    assert!(!on_board(&g, soldier));
    destroy(&mut g, priest);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 1, "it ceased to exist in exile");
}

#[test]
fn cr_714_2_proliferate_skips_no_chapter() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::history_of_benalia(), &[]);
    assert_eq!((count(&g, saga, CounterType::Lore), named(&g, "Knight")), (1, 1));
    cast(&mut g, catalog::tezzerets_gambit(), &[]);
    assert_eq!(named(&g, "Knight"), 2);
    cast(&mut g, catalog::tezzerets_gambit(), &[]);
    assert!(!on_board(&g, saga), "chapter III, and it is sacrificed");
    let knight = tokens(&g, 0)[0];
    assert_eq!(pt(&g, knight), (4, 3));
}

#[test]
fn cr_301_7_a_vehicle_crewed_by_the_newly_come() {
    let mut g = pod(2);
    let copter = ready(&mut g, 0, catalog::smugglers_copter());
    let sick = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![sick] }).unwrap();
    drain_stack(&mut g);
    assert!(g.computed_permanent(copter).unwrap().card_types().contains(&CardType::Creature));
    assert!(attack(&mut g, copter, 1));
}

#[test]
fn cr_701_12_a_fight_with_one_side_gone() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::prey_upon(), &[perm(mine), perm(theirs)]);
    destroy(&mut g, theirs);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0);
}

#[test]
fn cr_603_a_titan_countered_still_strikes() {
    let mut g = pod(2);
    let [a, b] = [0, 1].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    let titan = announce(&mut g, 0, catalog::ulamog_the_ceaseless_hunger(), &[]);
    g.priority.player_with_priority = 1;
    flood(&mut g, 1);
    let no = hand(&mut g, 1, catalog::counterspell());
    g.perform_action(GameAction::CastSpell { card_id: no, target: Some(perm(titan)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, titan));
    assert!(!on_board(&g, a) || !on_board(&g, b));
}

#[test]
fn cr_702_49_ninjutsu_and_its_mana() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ninja = hand(&mut g, 0, catalog::ninja_of_the_deep_hours());
    attack(&mut g, bear, 1);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.priority.player_with_priority = 0;
    let swap = GameAction::Ninjutsu { ninja, returning: bear };
    g.players[0].mana_pool.add_restricted(Color::Blue, 2, SpendRestriction::CreatureOnly);
    assert!(g.clone().perform_action(swap.clone()).is_err(), "not a cast");
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_restricted(Color::Blue, 2, SpendRestriction::AbilitiesOnly);
    let held = cards(&g, 0);
    g.perform_action(swap).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bear) && on_board(&g, ninja));
    script(&mut g, [yes()]);
    combat(&mut g);
    assert_eq!((life(&g, 1), cards(&g, 0)), (18, held + 1));
}

#[test]
fn cr_202_3_a_needle_and_a_mana_ability() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Boros Signet".into())]);
    enters(&mut g, 1, catalog::pithing_needle());
    drain_stack(&mut g);
    let signet = ready(&mut g, 0, catalog::boros_signet());
    let use_it = |g: &mut GameState| {
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(1);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: signet, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        })
        .is_ok()
    };
    assert!(use_it(&mut g), "Pithing Needle lets mana abilities be");
    let mut g = pod(2);
    let signet2 = ready(&mut g, 0, catalog::boros_signet());
    script(&mut g, [DecisionAnswer::NamedCard("Boros Signet".into())]);
    enters(&mut g, 1, catalog::phyrexian_revoker());
    drain_stack(&mut g);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    let act = GameAction::ActivateAbility {
        card_id: signet2, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    };
    assert!(g.perform_action(act).is_err(), "Phyrexian Revoker doesn't");
}

#[test]
fn cr_715_a_countered_adventure() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let rider = hand(&mut g, 0, catalog::murderous_rider());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure {
        card_id: rider, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, rider), "it didn't resolve, so it isn't exiled");
}

#[test]
fn cr_800_a_theft_ends_with_the_turn() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    g.battlefield_find_mut(angel).unwrap().tapped = true;
    cast(&mut g, catalog::act_of_treason(), &[perm(angel)]);
    assert_eq!((tapped(&g, angel), has(&g, angel, Keyword::Haste)), (false, true));
    assert!(attack(&mut g, angel, 1));
    combat(&mut g);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 1);
    assert_eq!(life(&g, 1), 16);
}

#[test]
fn cr_119_8_an_emperion_pays_nothing() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::platinum_emperion());
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 20);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    let blade = hand(&mut g, 0, catalog::dismember());
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpell { card_id: blade, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err(), "no life to pay Phyrexian mana with");
}

#[test]
fn cr_701_5_a_remanded_flashback_and_a_lapse() {
    let mut g = pod(2);
    let spell = announce(&mut g, 0, catalog::divination(), &[]);
    let no = hand(&mut g, 1, catalog::memory_lapse());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: no, target: Some(perm(spell)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(spell));
    // CR 702.34a — a flashback spell sent anywhere from the stack is exiled instead.
    let old = bury(&mut g, 0, catalog::think_twice());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFlashback { card_id: old, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let no = hand(&mut g, 1, catalog::commander_text(&catalog::remand()).unwrap());
    g.priority.player_with_priority = 1;
    flood(&mut g, 1);
    g.perform_action(GameAction::CastSpell { card_id: no, target: Some(perm(old)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, old) && !in_hand(&g, 0, old));
}

#[test]
fn cr_724_2_the_monarch_changes_hands() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::queen_marchesa());
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(0));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    attack(&mut g, bear, 0);
    combat(&mut g);
    assert_eq!(g.monarch, Some(1));
    let held = cards(&g, 1);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 1), held + 1, "their end step draws");
    assert_eq!(tokens(&g, 0).len(), 1, "and Marchesa's Assassin comes");
}

#[test]
fn cr_702_116_myriad_for_everyone_else() {
    let mut g = pod(4);
    let blade = ready(&mut g, 0, catalog::blade_of_selves());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(blade).unwrap().attached_to = Some(bear);
    attack(&mut g, bear, 1);
    script(&mut g, [yes(), yes(), yes()]);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
    combat(&mut g);
    assert_eq!((1..4).map(|s| life(&g, s)).collect::<Vec<_>>(), [18, 18, 18]);
    assert_eq!(tokens(&g, 0).len(), 0, "exiled at end of combat");
}

#[test]
fn cr_603_3_a_blinked_attacker_leaves_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, bear, 1);
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    assert!(on_board(&g, bear));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    assert!(!tapped(&g, bear));
}

#[test]
fn cr_113_7_a_bombarded_thief() {
    // Sacrificed as a cost in response: a theft of it does nothing.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let gun = ready(&mut g, 0, catalog::goblin_bombardment());
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::act_of_treason(), &[perm(bear)]);
    assert!(activate(&mut g, gun, 0, &[Target::Player(1)]));
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), in_graveyard(&g, 0, bear)), (19, true));
}
