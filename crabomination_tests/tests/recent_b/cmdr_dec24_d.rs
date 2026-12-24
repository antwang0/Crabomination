//! The two-hundred-fifteenth Commander run: what a seat is asked to pay as
//! something resolves is what it can really pay.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::GameState;

use super::cmdr_kit::*;

fn person(g: &mut GameState, seat: usize) {
    g.players[seat].wants_ui = true;
    g.players[seat].manual_mana = true;
}

/// Seat 0 casts `card` off the mana it has.
fn play(g: &mut GameState, card: CardId) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    settle(g);
}

/// Everyone passes until the stack is empty or a question is open.
fn settle(g: &mut GameState) {
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn asked_amount(g: &GameState) -> Option<u32> {
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::ChooseAmount { max, .. }) => Some(*max),
        other => panic!("not an amount: {other:?}"),
    }
}

/// CR 107.3f — "you may pay {X}{R}": a Sol Ring is two of the X, and without red
/// there is nothing to offer.
#[test]
fn cr_107_3f_may_pay_x_offers_what_the_sources_make() {
    let mut g = pod(2);
    person(&mut g, 0);
    let dragon = ready(&mut g, 0, catalog::flameblast_dragon());
    let rings: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::sol_ring())).collect();
    ready(&mut g, 0, catalog::mountain());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: dragon, target: AttackTarget::Player(1) }])).unwrap();
    settle(&mut g);
    if matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseTarget { .. })) {
        g.submit_decision(DecisionAnswer::Target(Target::Player(1))).unwrap();
        settle(&mut g);
    }
    assert_eq!(asked_amount(&g), Some(4), "two Sol Rings; the Mountain is the {{R}}");
    let before = life(&g, 1);
    g.submit_decision(DecisionAnswer::Amount(4)).unwrap();
    settle(&mut g);
    assert_eq!(life(&g, 1), before - 4);
    assert!(rings.iter().all(|&r| tapped(&g, r)));
}

/// CR 207.2c / 601.2h — join forces: a bot pledges all its sources make, and a
/// person's pledge is paid though which land to tap was a choice.
#[test]
fn cr_207_2c_join_forces_pledges_are_what_can_be_paid() {
    let mut g = edh(2);
    g.players[1].manual_mana = true;
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    for land in [catalog::forest(), catalog::mountain(), catalog::island()] {
        ready(&mut g, 1, land);
    }
    for seat in 0..2 {
        for _ in 0..8 {
            on_top(&mut g, seat, catalog::plains());
        }
    }
    script(&mut g, [DecisionAnswer::Amount(9), DecisionAnswer::Amount(2)]);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    let spell = hand(&mut g, 0, catalog::alliance_of_arms());
    play(&mut g, spell);
    assert_eq!(tokens(&g, 0).len(), 6, "four from the Rings, two from the lands");
}

/// Leonin Arbiter's ruling: {2} any time that player has priority. A pod seat
/// that searches paid it, off its lands.
#[test]
fn a_pod_seat_pays_leonin_arbiter_off_its_lands() {
    let mut g = edh(2);
    ready(&mut g, 1, catalog::leonin_arbiter());
    on_top(&mut g, 0, catalog::forest());
    let lands: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::wastes())).collect();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    let spell = hand(&mut g, 0, catalog::rampant_growth());
    play(&mut g, spell);
    assert!(lands.iter().all(|&l| tapped(&g, l)), "the {{2}} is paid");
    assert_eq!(named(&g, "Forest"), 1);
}

/// CR 603.2d / 603.10a — "a triggered ability of a [Shaman / Ally / legendary
/// creature / permanent] you control triggers an additional time" looks back at a
/// permanent that died, so its own dies trigger is doubled too.
#[test]
fn cr_603_10a_a_doubler_reads_a_permanent_that_just_died() {
    use crabomination::card::{CreatureType, StaticAbility, Supertype};
    use crabomination::effect::StaticEffect;
    let realm = || crabomination::card::CardDefinition {
        static_abilities: vec![StaticAbility { description: "", effect: StaticEffect::DoubleControllerPermanentTriggers }],
        ..catalog::sol_ring()
    };
    for (doubler, twice) in [
        (catalog::harmonic_prodigy(), true),
        (catalog::katara_the_fearless(), true),
        (catalog::annie_joins_up(), true),
        (realm(), true),
        (catalog::sol_ring(), false),
    ] {
        let name = doubler.name;
        let mut g = edh(2);
        ready(&mut g, 0, doubler);
        let mut traveler = catalog::doomed_traveler();
        traveler.subtypes.creature_types = vec![CreatureType::Shaman, CreatureType::Ally];
        traveler.supertypes = vec![Supertype::Legendary];
        let id = ready(&mut g, 0, traveler);
        destroy(&mut g, id);
        assert_eq!(tokens(&g, 0).len(), 1 + usize::from(twice), "{name}");
    }
}

/// Teysa Karlov's and Drivnod's rulings (2019-01-25, 2023-02-04), CR 603.10a: a
/// creature dying at the same time as the doubler has its own dies trigger
/// doubled, whichever of them the engine moves first.
#[test]
fn cr_603_10a_a_doubler_that_dies_with_a_creature_doubles_its_trigger() {
    use crabomination::card::{CreatureType, Supertype};
    for doubler in [catalog::teysa_karlov, catalog::drivnod_carnage_dominus, catalog::harmonic_prodigy, catalog::katara_the_fearless, catalog::gandalf_the_white] {
        for doubler_first in [true, false] {
            let name = doubler().name;
            let mut g = edh(2);
            let mut traveler = catalog::doomed_traveler();
            traveler.subtypes.creature_types = vec![CreatureType::Shaman, CreatureType::Ally];
            traveler.supertypes = vec![Supertype::Legendary];
            if doubler_first {
                ready(&mut g, 0, doubler());
                ready(&mut g, 0, traveler);
            } else {
                ready(&mut g, 0, traveler);
                ready(&mut g, 0, doubler());
            }
            cast(&mut g, catalog::day_of_judgment(), &[]);
            assert_eq!(tokens(&g, 0).len(), 2, "{name}, first: {doubler_first}");
        }
    }
}

/// "Including Teysa itself dying": Skullclamp on a dying Teysa draws four, and a
/// creature that dies later, in the next step, has no Teysa.
#[test]
fn cr_603_10a_a_doubler_doubles_the_trigger_of_its_own_death_and_no_later_one() {
    let mut g = edh(2);
    let teysa = ready(&mut g, 0, catalog::teysa_karlov());
    let clamp = ready(&mut g, 0, catalog::skullclamp());
    g.battlefield_find_mut(clamp).unwrap().attached_to = Some(teysa);
    let traveler = ready(&mut g, 0, catalog::doomed_traveler());
    let before = g.players[0].hand.len();
    destroy(&mut g, teysa);
    assert_eq!(g.players[0].hand.len(), before + 4);
    destroy(&mut g, traveler);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// CR 603.2d / 614.12 — what doubles or stops enters triggers and enters at the
/// same time as a permanent governs that permanent's trigger, whichever the engine
/// puts down first (Yarok 2019-07-12, Panharmonicon 2021-03-19, Hushwing Gryff
/// 2014-07-18, Torpor Orb 2024-04-12, Elesh Norn 2023-02-04).
#[test]
fn cr_603_2d_an_entry_governor_that_enters_with_a_permanent_counts() {
    // (governor, its owner, draws).
    for (governor, seat, draws) in [
        (catalog::yarok_the_desecrated(), 0, 2),
        (catalog::elesh_norn_mother_of_machines(), 0, 2),
        (catalog::elesh_norn_mother_of_machines(), 1, 0),
        (catalog::hushbringer(), 1, 0),
        (catalog::hushwing_gryff(), 0, 0),
        (catalog::grizzly_bears(), 0, 1),
    ] {
        for first in [true, false] {
            let name = governor.name;
            let mut g = edh(2);
            if first {
                bury(&mut g, seat, governor.clone());
                bury(&mut g, 0, catalog::elvish_visionary());
            } else {
                bury(&mut g, 0, catalog::elvish_visionary());
                bury(&mut g, seat, governor.clone());
            }
            cast(&mut g, catalog::living_death(), &[]);
            assert_eq!(cards(&g, 0), draws, "{name} of seat {seat}, first: {first}");
        }
    }
    for (governor, draws) in [(catalog::panharmonicon(), 2), (catalog::torpor_orb(), 1)] {
        for first in [true, false] {
            let name = governor.name;
            let mut g = edh(2);
            let mut both = [governor.clone(), catalog::ichor_wellspring()];
            if !first {
                both.reverse();
            }
            for card in both {
                bury(&mut g, 0, card);
            }
            cast(&mut g, catalog::open_the_vaults(), &[]);
            assert_eq!(cards(&g, 0), draws, "{name}, first: {first}");
        }
    }
}
