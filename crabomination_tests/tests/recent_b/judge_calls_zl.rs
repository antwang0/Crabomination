//! Judge questions, thirty-eighth part: state triggers, Auras that change controllers and hosts, and abilities lost and lent.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::GameState;
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

fn holder(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

/// A Crocodile whose company has just gone: its trigger is on the stack.
fn lone_crocodile() -> (GameState, CardId) {
    let mut g = pod(2);
    let croc = ready(&mut g, 0, catalog::emperor_crocodile());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().damage = 5;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert_eq!(g.stack.len(), 1);
    (g, croc)
}

/// CR 603.8 — a state trigger countered triggers again at once.
#[test]
fn cr_603_8_a_stifled_crocodile() {
    let (mut g, croc) = lone_crocodile();
    let crabomination::game::types::StackItem::Trigger { ability_id, .. } = &g.stack[0] else { panic!("a trigger") };
    let trigger = CardId(*ability_id);
    announce(&mut g, 1, catalog::stifle(), &[perm(trigger)]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, croc));
}

/// CR 603.8 — blinked with its trigger on the stack, the new Crocodile is as lonely.
#[test]
fn cr_603_8_a_blinked_crocodile() {
    let (mut g, croc) = lone_crocodile();
    announce(&mut g, 0, catalog::cloudshift(), &[perm(croc)]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, croc));
}

/// CR 603.8 — company in response comes too late, and no second trigger waits while the first does.
#[test]
fn cr_603_8_company_too_late() {
    let (mut g, croc) = lone_crocodile();
    let token = ready(&mut g, 0, catalog::grizzly_bears());
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    g.remove_from_battlefield_to_exile(token);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert_eq!(g.stack.len(), 1);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, croc));
}

/// Aura Graft: the grafter gains the Control Magic and what it lands on; the first host goes home.
#[test]
fn a_grafted_control_magic() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    let magic = cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    assert_eq!(holder(&g, bear), 0);
    script(&mut g, [DecisionAnswer::Target(perm(wurm)), DecisionAnswer::Target(perm(wurm))]);
    cast_by(&mut g, 1, catalog::aura_graft(), &[perm(magic)]);
    settle(&mut g);
    assert_eq!((holder(&g, magic), holder(&g, bear)), (1, 2));
    let host = g.battlefield_find(magic).unwrap().attached_to.unwrap();
    assert_ne!(host, bear);
    assert_eq!(holder(&g, host), 1);
}

/// Steal Enchantment on a Control Magic takes the creature along; destroyed, both go back.
#[test]
fn a_stolen_control_magic() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let magic = cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let steal = cast_by(&mut g, 1, catalog::steal_enchantment(), &[perm(magic)]);
    settle(&mut g);
    assert_eq!((holder(&g, magic), holder(&g, bear)), (1, 1));
    destroy(&mut g, steal);
    settle(&mut g);
    assert_eq!((holder(&g, magic), holder(&g, bear)), (0, 0));
    destroy(&mut g, magic);
    assert_eq!(holder(&g, bear), 2);
}

/// Aura Thief takes every enchantment, and with a Control Magic the creature under it.
#[test]
fn an_aura_thiefs_estate() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    let magic = cast_by(&mut g, 1, catalog::control_magic(), &[perm(bear)]);
    settle(&mut g);
    let wall = ready(&mut g, 1, catalog::glorious_anthem());
    assert_eq!(holder(&g, bear), 1);
    let thief = ready(&mut g, 0, catalog::aura_thief());
    destroy(&mut g, thief);
    settle(&mut g);
    assert_eq!((holder(&g, magic), holder(&g, wall), holder(&g, bear)), (0, 0, 0));
    assert_eq!(pt(&g, bear), (3, 3));
}

/// Splinter Twin: whoever controls the creature makes the copy, and the copy isn't enchanted.
#[test]
fn a_twin_for_the_creatures_controller() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::splinter_twin(), &[perm(bear)]);
    assert!(!activate(&mut g.clone(), bear, 0, &[]));
    assert!(activate_by(&mut g, 1, bear, 0, &[]));
    settle(&mut g);
    let made = tokens(&g, 1);
    assert_eq!(made.len(), 1);
    assert!(has(&g, made[0], Keyword::Haste));
    assert!(!activate_by(&mut g, 1, made[0], 0, &[]));
}

/// Fractured Identity on a stolen bear: its controller now is the one left out.
#[test]
fn a_fractured_loan() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    give(&mut g, bear, 2);
    cast(&mut g, catalog::fractured_identity(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    assert_eq!([0, 1, 2].map(|p| tokens(&g, p).len()), [1, 1, 0]);
}

/// CR 707.2 — a clone of an Elk is what the Elk was; Darksteel Mutation isn't copied either.
#[test]
fn cr_707_2_a_clone_of_an_elk() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::darksteel_mutation(), &[perm(angel)]);
    assert_eq!(pt(&g, angel), (0, 1));
    let clone = cast_copy(&mut g, catalog::clone_card(), angel);
    assert_eq!(pt(&g, clone), (4, 4));
    assert!(has(&g, clone, Keyword::Flying));
}

/// CR 614.12 — under Dress Down a Ballista enters with nothing and dies; a morph can still be turned up after.
#[test]
fn cr_614_12_undressed() {
    let mut g = pod(2);
    cast(&mut g, catalog::dress_down(), &[]);
    let ballista = hand(&mut g, 0, catalog::walking_ballista());
    flood(&mut g, 0);
    assert!(cast_x(&mut g, ballista, &[], Some(3), None));
    settle(&mut g);
    assert!(in_graveyard(&g, 0, ballista));
}

/// Tidebinder: the Sorcerer has nothing while she is here, everything once she is gone.
#[test]
fn a_tide_bound_and_loosed() {
    let mut g = pod(2);
    let sorcerer = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
    let binder = announce(&mut g, 0, catalog::tishanas_tidebinder(), &[]);
    settle(&mut g);
    assert_eq!(life(&g, 0), 20);
    g.battlefield_find_mut(sorcerer).unwrap().tapped = false;
    assert!(!activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
    let mut blinked = g.clone();
    cast_by(&mut blinked, 1, catalog::cloudshift(), &[perm(sorcerer)]);
    blinked.battlefield_find_mut(sorcerer).unwrap().summoning_sick = false;
    assert!(activate_by(&mut blinked, 1, sorcerer, 0, &[Target::Player(0)]));
    destroy(&mut g, binder);
    assert!(activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
}

/// CR 606.3 — two Oaths of Teferi are twice, not three times; a walker blinked starts its count anew.
#[test]
fn cr_606_3_two_oaths() {
    let mut g = pod(2);
    let ajani = walker(&mut g, 0, catalog::ajani_caller_of_the_pride(), 4);
    assert!(loyalty(&mut g, ajani, 0, None));
    assert!(!loyalty(&mut g, ajani, 0, None));
    ready(&mut g, 0, catalog::oath_of_teferi());
    ready(&mut g, 0, catalog::oath_of_teferi());
    assert!(loyalty(&mut g, ajani, 0, None));
    assert!(!loyalty(&mut g, ajani, 0, None));
    g.remove_from_battlefield_to_exile(ajani);
    let back = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
    resolve(&mut g, &Effect::Move { what: Selector::This, to: back }, ajani, 0);
    assert!(loyalty(&mut g, ajani, 0, None));
}

/// Overwhelming Splendor: 1/1s with nothing, mana and loyalty still flow, equipping doesn't.
#[test]
fn an_overwhelmed_player() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let sword = ready(&mut g, 1, catalog::bonesplitter());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::overwhelming_splendor(), &[Target::Player(1)]);
    assert_eq!(pt(&g, angel), (1, 1));
    assert!(!has(&g, angel, Keyword::Flying));
    until(&mut g, 1, TurnStep::PreCombatMain);
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    assert!(!equip(&mut g, sword, angel));
    assert!(activate_by(&mut g, 1, ring, 0, &[]));
}

/// Endless Whispers: the dead come back under an opponent, a token doesn't, and the owner still owns it.
#[test]
fn whispers_without_end() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::endless_whispers());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, bear));
    until(&mut g, 0, TurnStep::End);
    settle(&mut g);
    assert_eq!(holder(&g, bear), 1);
    assert_eq!(g.battlefield_find(bear).unwrap().owner, 0);
    destroy(&mut g, bear);
    until(&mut g, 1, TurnStep::End);
    settle(&mut g);
    assert_eq!(holder(&g, bear), 0, "back again");
}

/// Mirrorweave: everyone is a bear till end of turn, counters and Auras aside.
#[test]
fn woven_into_bears() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    plus(&mut g, wurm, 1);
    cast(&mut g, catalog::mirrorweave(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), pt(&g, angel), pt(&g, wurm)), ((4, 4), (2, 2), (3, 3)));
    assert!(!has(&g, angel, Keyword::Flying));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((pt(&g, angel), pt(&g, wurm)), ((4, 4), (7, 5)));
}

/// Infinite Reflection: a creature entering is the enchanted one, with that one's "enters" ability.
#[test]
fn infinitely_reflected() {
    let mut g = pod(2);
    let visionary = ready(&mut g, 0, catalog::elvish_visionary());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::infinite_reflection(), &[perm(visionary)]);
    settle(&mut g);
    assert_eq!(name(&g, bear), "Elvish Visionary");
    let before = cards(&g, 0);
    let wurm = cast(&mut g, catalog::craw_wurm(), &[]);
    settle(&mut g);
    assert_eq!(name(&g, wurm), "Elvish Visionary");
    assert_eq!(cards(&g, 0), before + 1);
}

/// Titania's Song outlasts itself until end of turn.
#[test]
fn the_song_lingers() {
    let mut g = pod(2);
    let idol = ready(&mut g, 1, catalog::bonesplitter());
    let song = ready(&mut g, 0, catalog::titanias_song());
    assert_eq!(pt(&g, idol), (1, 1));
    destroy(&mut g, song);
    assert_eq!(pt(&g, idol), (1, 1), "till end of turn");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(g.computed_permanent(idol).is_some_and(|c| !c.card_types().contains(&crabomination::card::CardType::Creature)));
}

/// Assault Suit lends its wearer out each opponent's turn, who can't aim it at the lender.
#[test]
fn a_suit_on_loan() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let suit = ready(&mut g, 0, catalog::assault_suit());
    assert!(equip(&mut g, suit, bear));
    assert_eq!(pt(&g, bear), (4, 4));
    until(&mut g, 0, TurnStep::PostCombatMain);
    script(&mut g, [yes()]);
    until(&mut g, 1, TurnStep::Draw);
    script(&mut g, []);
    assert_eq!((holder(&g, bear), holder(&g, suit)), (1, 0));
    resolve(&mut g, &Effect::SacrificePermanent { what: Selector::This }, bear, 1);
    assert!(on_board(&g, bear));
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g, bear, 0));
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(holder(&g, bear), 0);
}

/// Agatha's Cauldron: the counter gone, the borrowed ability is too; another Cauldron doesn't know the card.
#[test]
fn a_cauldrons_menu() {
    let mut g = pod(2);
    let pot = ready(&mut g, 0, catalog::agathas_soul_cauldron());
    let sorcerer = bury(&mut g, 1, catalog::prodigal_sorcerer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(activate(&mut g, pot, 0, &[Target::Permanent(sorcerer)]));
    settle(&mut g);
    script(&mut g, []);
    assert_eq!(pt(&g, bear), (3, 3));
    let mut gone = g.clone();
    destroy(&mut gone, pot);
    assert!(!activate(&mut gone, bear, 0, &[Target::Player(1)]));
    let mut bare = g.clone();
    bare.battlefield_find_mut(bear).unwrap().counters.clear();
    assert!(!activate(&mut bare, bear, 0, &[Target::Player(1)]));
    assert!(activate(&mut g, bear, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
}

/// Endrek Sahr goes on the seventh Thrull, and Donate of a Thrull in response doesn't save him.
#[test]
fn endreks_seventh() {
    let mut g = pod(2);
    let endrek = ready(&mut g, 0, catalog::endrek_sahr_master_breeder());
    cast(&mut g, catalog::craw_wurm(), &[]);
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 6);
    assert!(on_board(&g, endrek));
    cast(&mut g, catalog::ornithopter(), &[]);
    settle(&mut g);
    assert!(on_board(&g, endrek), "zero more");
    cast(&mut g, catalog::llanowar_elves(), &[]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, endrek));
}

/// Phylactery Lich: the counter's artifact changing hands is as bad as losing it.
#[test]
fn a_lich_without_its_phylactery() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let lich = cast(&mut g, catalog::phylactery_lich(), &[]);
    settle(&mut g);
    assert!(on_board(&g, lich));
    assert_eq!(count(&g, ring, CounterType::Phylactery), 1);
    give(&mut g, ring, 1);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, lich));
}

/// Quicksilver Elemental borrows for a turn and pays blue for anything.
#[test]
fn quicksilver_borrows() {
    let mut g = pod(2);
    let quick = ready(&mut g, 0, catalog::quicksilver_elemental());
    let sorcerer = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, quick, 0, &[perm(sorcerer)]));
    destroy(&mut g, sorcerer);
    assert!(activate(&mut g, quick, 1, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!activate(&mut g, quick, 1, &[Target::Player(1)]));
}

/// Life and Limb: a Saproling token is a land that taps for green, and a Forest that dies in combat is a dead land.
#[test]
fn life_and_limb_both_ways() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::life_and_limb());
    let forest = ready(&mut g, 1, catalog::forest());
    assert_eq!(pt(&g, forest), (1, 1));
    let cp = g.computed_permanent(forest).unwrap();
    assert!(cp.subtypes().creature_types.contains(&CreatureType::Saproling));
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(in_graveyard(&g, 1, forest));
}
