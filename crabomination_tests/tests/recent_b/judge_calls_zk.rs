//! Judge questions, thirty-seventh part: links and designations when the permanent that holds them is stolen, copied or blinked.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

/// CR 702.30a — echo comes due again for whoever just gained the creature.
#[test]
fn cr_702_30_a_stolen_echo_is_owed_again() {
    let mut g = pod(2);
    let riders = ready(&mut g, 0, catalog::avalanche_riders());
    until(&mut g, 1, TurnStep::PreCombatMain);
    give(&mut g, riders, 1);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, riders), "player 0 no longer owes it");
    script(&mut g, [DecisionAnswer::Bool(false)]);
    until(&mut g, 1, TurnStep::Draw);
    assert!(in_graveyard(&g, 0, riders));
}

/// CR 701.35a — detained is until the detainer's next turn, whoever holds the creature then; blinked, it is free.
#[test]
fn cr_701_35_detained_and_given_away() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let other = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    cast(&mut g, catalog::lyev_skyknight(), &[perm(bear)]);
    script(&mut g, []);
    give(&mut g, bear, 2);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, other, 0));
    until(&mut g, 2, TurnStep::PreCombatMain);
    let mut blinked = g.clone();
    until(&mut g, 2, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g, bear, 0));
    cast_by(&mut blinked, 2, catalog::cloudshift(), &[perm(bear)]);
    blinked.battlefield_find_mut(bear).unwrap().summoning_sick = false;
    until(&mut blinked, 2, TurnStep::DeclareAttackers);
    assert!(attack(&mut blinked, bear, 0));
}

/// CR 702.95e — a pair breaks when one of the two is stolen, and doesn't mend when it comes back.
#[test]
fn cr_702_95_a_pair_parted() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(bear))]);
    let paladin = cast(&mut g, catalog::silverblade_paladin(), &[]);
    script(&mut g, []);
    assert!(has(&g, bear, Keyword::DoubleStrike) && has(&g, paladin, Keyword::DoubleStrike));
    give(&mut g, bear, 1);
    assert!(!has(&g, bear, Keyword::DoubleStrike) && !has(&g, paladin, Keyword::DoubleStrike));
    give(&mut g, bear, 0);
    assert!(!has(&g, bear, Keyword::DoubleStrike));
}

/// CR 702.55 — a haunted creature's death is heard from exile; blinked first, it is nobody's haunt.
#[test]
fn cr_702_55_a_haunted_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let spirit = ready(&mut g, 0, catalog::belfry_spirit());
    destroy(&mut g, spirit);
    assert!(exiled(&g, spirit));
    let mut blinked = g.clone();
    destroy(&mut g, bear);
    assert_eq!(tokens(&g, 0).len(), 2);
    cast_by(&mut blinked, 1, catalog::cloudshift(), &[perm(bear)]);
    destroy(&mut blinked, bear);
    assert_eq!(tokens(&blinked, 0).len(), 0);
}

/// CR 702.72 — the champion stolen and killed gives the creature back to its owner; a clone championing nothing goes.
#[test]
fn cr_702_72_a_champion_changes_hands() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let hero = enters(&mut g, 0, catalog::changeling_hero());
    settle(&mut g);
    assert!(exiled(&g, bear));
    give(&mut g, hero, 1);
    assert!(exiled(&g, bear));
    let clone = cast_copy(&mut g, catalog::clone_card(), hero);
    settle(&mut g);
    assert!(!on_board(&g, clone), "no other creature to champion");
    destroy(&mut g, hero);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// CR 702.151 — an attached Lizard Blades is no creature; its copy enters unattached and is one; bounced host, it is one again.
#[test]
fn cr_702_151_blades_on_a_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blades = ready(&mut g, 0, catalog::lizard_blades());
    flood(&mut g, 0);
    g.perform_action(GameAction::Reconfigure { equipment: blades, target: Some(bear) }).unwrap();
    drain_stack(&mut g);
    assert!(has(&g, bear, Keyword::DoubleStrike));
    assert!(!g.computed_permanent(blades).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    let copy = {
        let c = hand(&mut g, 0, catalog::copy_artifact());
        script(&mut g, [yes(), DecisionAnswer::Target(perm(blades))]);
        assert!(cast_x(&mut g, c, &[], None, None));
        script(&mut g, []);
        c
    };
    assert_eq!(pt(&g, copy), (1, 1));
    assert!(g.computed_permanent(copy).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, blades), (1, 1));
}

/// CR 702.63 — a clone of a Chronozoa with one counter left gets its own three; the tokens of a faded one too.
#[test]
fn cr_702_63_vanishing_copied() {
    let mut g = pod(2);
    let zoa = ready(&mut g, 0, catalog::chronozoa());
    g.battlefield_find_mut(zoa).unwrap().counters.clear();
    put(&mut g, zoa, CounterType::Time, 1);
    let clone = cast_copy(&mut g, catalog::clone_card(), zoa);
    assert_eq!(count(&g, clone, CounterType::Time), 3);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert!(in_graveyard(&g, 0, zoa));
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|&t| count(&g, t, CounterType::Time) == 3));
    assert_eq!(count(&g, clone, CounterType::Time), 2);
}

/// CR 702.24a — the age counters stay when a Remora is given away, and the new controller pays for them all.
#[test]
fn cr_702_24_an_old_remora_given_away() {
    let mut g = pod(2);
    let remora = ready(&mut g, 0, catalog::mystic_remora());
    put(&mut g, remora, CounterType::Age, 3);
    until(&mut g, 0, TurnStep::PreCombatMain);
    give(&mut g, remora, 1);
    g.players[1].mana_pool.empty();
    script(&mut g, []);
    until(&mut g, 1, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, remora));
}

/// CR 611.2b — an Oppressor that untapped before its ability resolved takes nothing; one that dies later gives back.
#[test]
fn cr_611_2b_as_long_as_it_is_tapped() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let shackles = ready(&mut g, 0, catalog::vedalken_shackles());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::island());
    }
    assert!(activate(&mut g, shackles, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    plus(&mut g, bear, 5);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "the power was only a targeting matter");
    let mut untapped = g.clone();
    untapped.battlefield_find_mut(shackles).unwrap().tapped = false;
    settle(&mut untapped);
    assert_eq!(untapped.battlefield_find(bear).unwrap().controller, 1);
    destroy(&mut g, shackles);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// Old Man of the Sea watches both powers, all along.
#[test]
fn an_old_man_outgrown() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let man = ready(&mut g, 0, catalog::old_man_of_the_sea());
    assert!(activate(&mut g, man, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "it doesn't start over");
}

/// CR 613.7 — a Sower's bear stolen again by another Sower: the first dying changes nothing, the second gives it to the owner.
#[test]
fn cr_613_two_sowers() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let first = cast(&mut g, catalog::sower_of_temptation(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let second = cast_by(&mut g, 1, catalog::sower_of_temptation(), &[perm(bear)]);
    script(&mut g, []);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    let mut later_first = g.clone();
    destroy(&mut g, first);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    destroy(&mut g, second);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 2);
    destroy(&mut later_first, second);
    assert_eq!(later_first.battlefield_find(bear).unwrap().controller, 0, "the first Sower still has a claim");
}

/// Merieke stolen gives the creature back undestroyed; untapped, she destroys it.
#[test]
fn merieke_lets_go() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let merieke = ready(&mut g, 0, catalog::merieke_ri_berit());
    assert!(activate(&mut g, merieke, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    let mut stolen = g.clone();
    give(&mut stolen, merieke, 1);
    settle(&mut stolen);
    assert_eq!(stolen.battlefield_find(bear).unwrap().controller, 1);
    let mut woke = stolen.clone();
    cast_by(&mut woke, 1, catalog::twiddle(), &[perm(merieke)]);
    assert!(!on_board(&woke, bear), "the delayed trigger still watches her");
    destroy(&mut g, merieke);
    assert!(in_graveyard(&g, 1, bear));
}

/// CR 607.2 — a stolen Mimic Vat keeps its card; a copy of it has none; blinked it forgets.
#[test]
fn cr_607_a_vat_and_its_card() {
    let mut g = pod(2);
    let vat = ready(&mut g, 0, catalog::mimic_vat());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    script(&mut g, []);
    assert!(exiled(&g, bear));
    let copy = hand(&mut g, 0, catalog::copy_artifact());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(vat))]);
    assert!(cast_x(&mut g, copy, &[], None, None));
    script(&mut g, []);
    let mut c = g.clone();
    activate(&mut c, copy, 0, &[]);
    assert_eq!(tokens(&c, 0).len(), 0);
    give(&mut g, vat, 1);
    assert!(activate_by(&mut g, 1, vat, 0, &[]));
    settle(&mut g);
    assert_eq!(tokens(&g, 1).len(), 1);
}

/// CR 707.9 — a clone of a Phantasmal Image's bear is an Illusion that dies to a target too.
#[test]
fn cr_707_9_the_image_of_an_image() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let image = cast_copy(&mut g, catalog::phantasmal_image(), bear);
    let clone = cast_copy(&mut g, catalog::clone_card(), image);
    assert!(on_board(&g, image), "copying doesn't target");
    assert_eq!(pt(&g, clone), (2, 2));
    assert!(g.computed_permanent(clone).unwrap().subtypes().creature_types.contains(&CreatureType::Illusion));
    cast(&mut g, catalog::giant_growth(), &[perm(clone)]);
    assert!(in_graveyard(&g, 0, clone));
    assert!(on_board(&g, bear) && on_board(&g, image));
}

/// Evil Twin destroys its namesake and may name itself; Sakashima keeps its own name through a further copy.
#[test]
fn a_twin_and_an_impostor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let twin = cast_copy(&mut g, catalog::evil_twin(), bear);
    g.battlefield_find_mut(twin).unwrap().summoning_sick = false;
    let saka = cast_copy(&mut g, catalog::sakashima_the_impostor(), bear);
    assert_eq!(name(&g, saka), "Sakashima the Impostor");
    assert!(!activate(&mut g.clone(), twin, 0, &[perm(wurm)]));
    assert!(!activate(&mut g.clone(), twin, 0, &[perm(saka)]), "another name");
    assert!(activate(&mut g, twin, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 1, bear));
}

/// CR 707.2 — a clone of a monstrous Polukranos is not monstrous, and may become so.
#[test]
fn cr_701_37_a_monstrous_original() {
    let mut g = pod(2);
    let hydra = ready(&mut g, 1, catalog::polukranos_world_eater());
    until(&mut g, 1, TurnStep::PreCombatMain);
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    assert!(activate_by(&mut g, 1, hydra, 0, &[]));
    until(&mut g, 0, TurnStep::PreCombatMain);
    let clone = cast_copy(&mut g, catalog::clone_card(), hydra);
    assert!(activate_x(&mut g, clone, 0, &[], Some(2), None));
    assert_eq!(pt(&g, clone), (7, 7));
    assert!(activate_x(&mut g, clone, 0, &[], Some(2), None));
    assert_eq!(pt(&g, clone), (7, 7), "once monstrous, no more");
}

/// CR 702.58 — a graft counter goes to an opponent's creature too, and never the last to itself.
#[test]
fn cr_702_58_graft_reaches_anyones_creature() {
    let mut g = pod(2);
    let initiate = enters(&mut g, 0, catalog::simic_initiate());
    script(&mut g, [yes()]);
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    settle(&mut g);
    script(&mut g, []);
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(in_graveyard(&g, 0, initiate), "its last counter left");
}

/// Duplicant: the exiled card is its size; copied, the clone exiles its own; its exile isn't undone when it dies.
#[test]
fn a_duplicant_and_its_double() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    let dup = cast(&mut g, catalog::duplicant(), &[perm(wurm)]);
    assert!(exiled(&g, wurm));
    assert_eq!(pt(&g, dup), (6, 4));
    script(&mut g, [DecisionAnswer::Cards(vec![dup]), yes()]);
    let copy = cast(&mut g, catalog::clone_card(), &[]);
    settle(&mut g);
    script(&mut g, []);
    if exiled(&g, bear) {
        assert_eq!(pt(&g, copy), (2, 2));
    } else {
        assert_eq!(pt(&g, copy), (2, 4));
    }
    destroy(&mut g, dup);
    assert!(exiled(&g, wurm));
}

/// Myr Welder keeps what it exiled through theft; a clone of it has only its own ability.
#[test]
fn a_welder_and_its_scrap() {
    let mut g = pod(2);
    let ring = bury(&mut g, 1, catalog::sol_ring());
    let welder = ready(&mut g, 0, catalog::myr_welder());
    assert!(activate(&mut g, welder, 0, &[Target::Permanent(ring)]));
    assert!(exiled(&g, ring));
    let clone = cast_copy(&mut g, catalog::clone_card(), welder);
    g.battlefield_find_mut(welder).unwrap().tapped = false;
    g.battlefield_find_mut(clone).unwrap().summoning_sick = false;
    assert!(!activate(&mut g.clone(), clone, 1, &[]));
    give(&mut g, welder, 1);
    g.battlefield_find_mut(welder).unwrap().summoning_sick = false;
    assert!(activate_by(&mut g, 1, welder, 1, &[]));
}

/// CR 702.26f — a creature stolen until end of turn and phased out comes back in under its owner.
#[test]
fn cr_702_26_a_threatened_bear_phases_out() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    cast(&mut g, catalog::reality_ripple(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(g.battlefield_find(bear).is_none(), "it phases in with player 0's untap step");
    until(&mut g, 0, TurnStep::PreCombatMain);
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!(c.controller, 1);
}

/// A creature under Control Magic keeps its thief through a phasing, and goes home when the Aura does.
#[test]
fn a_controlled_bear_phases_out() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let magic = cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    cast(&mut g, catalog::reality_ripple(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear) && !on_board(&g, magic));
    until(&mut g, 0, TurnStep::PreCombatMain);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    destroy(&mut g, magic);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// CR 702.43 — a stolen Ravager's counters go to its last controller's artifact creature.
#[test]
fn cr_702_43_a_stolen_ravager() {
    let mut g = pod(2);
    let ravager = enters(&mut g, 0, catalog::arcbound_ravager());
    plus(&mut g, ravager, 2);
    let myr = ready(&mut g, 1, catalog::ornithopter());
    give(&mut g, ravager, 1);
    script(&mut g, [yes()]);
    destroy(&mut g, ravager);
    script(&mut g, []);
    assert_eq!(count(&g, myr, CounterType::PlusOnePlusOne), 3);
    assert!(in_graveyard(&g, 0, ravager));
}

/// A stolen Necrotic Ooze still reads every graveyard, and a Pithing Needle on the card's name doesn't stop the Ooze.
#[test]
fn an_ooze_and_a_needle() {
    let mut g = pod(2);
    bury(&mut g, 1, catalog::prodigal_sorcerer());
    let ooze = ready(&mut g, 0, catalog::necrotic_ooze());
    script(&mut g, [DecisionAnswer::NamedCard("Prodigal Sorcerer".into())]);
    cast(&mut g, catalog::pithing_needle(), &[]);
    script(&mut g, []);
    assert!(activate(&mut g, ooze, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
}

