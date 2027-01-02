//! The fourth read (two-hundred-sixty-seventh): one trigger for each of several at once, whose untap step it is, and what
//! a state-based action remembers.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};

const PLUS: CounterType = CounterType::PlusOnePlusOne;

/// Seat 0 casts `def` with X = `x`.
fn cast_for(g: &mut GameState, def: CardDefinition, x: u32) {
    let id = hand(g, 0, def);
    flood(g, 0);
    assert!(cast_x(g, id, &[], Some(x), None));
}

fn bestow(g: &mut GameState, host: CardId) -> CardId {
    let card_id = hand(g, 0, catalog::boon_satyr());
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastBestow { card_id, target: Some(perm(host)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    card_id
}

// ── One for each ────────────────────────────────────────────────────────────

/// CR 603.2c — a Psychogenic Probe hurts each player a Timetwister has shuffle.
#[test]
fn cr_603_2c_a_probe_for_each_shuffle() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::psychogenic_probe());
    let was: Vec<_> = (0..3).map(|s| life(&g, s)).collect();
    cast(&mut g, catalog::timetwister(), &[]);
    assert!((0..3).all(|s| was[s] - life(&g, s) == 2));
}

/// CR 603.2c — a Karmic Justice answers each land an Armageddon destroys.
#[test]
fn cr_603_2c_justice_for_each_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::karmic_justice());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::forest());
        ready(&mut g, 1, catalog::sol_ring());
    }
    script(&mut g, vec![yes(); 3]);
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::armageddon(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sol Ring"), 0, "{}", asked(&g));
}

/// CR 603.2c — King T'Challa draws for each player's second card.
#[test]
fn cr_603_2c_a_king_for_each_second_card() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::king_tchalla());
    let held = cards(&g, 0);
    cast_for(&mut g, catalog::prosperity(), 2);
    assert_eq!(cards(&g, 0), held + 4);
}

/// CR 603.2c — Taii Wakeen draws for each creature a Pyroclasm deals its toughness.
#[test]
fn cr_603_2c_a_perfect_shot_each() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::taii_wakeen_perfect_shot());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    let held = cards(&g, 0);
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert_eq!(cards(&g, 0), held + 2);
}

/// CR 603.2c — a Lullmage Mentor sees each spell a Swift Silence counters.
#[test]
fn cr_603_2c_a_merfolk_each() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lullmage_mentor());
    for _ in 0..2 {
        announce(&mut g, 1, catalog::lightning_bolt(), &[crabomination::game::types::Target::Player(0)]);
    }
    script(&mut g, vec![yes(); 2]);
    announce(&mut g, 0, catalog::swift_silence(), &[]);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2, "{}", asked(&g));
}

/// CR 120.10 — Toralf passes on the excess of each creature a Pyroclasm overkills.
#[test]
fn cr_120_10_each_ones_excess() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::toralf_god_of_fury());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::llanowar_elves());
    }
    let was = life(&g, 1);
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert_eq!(was - life(&g, 1), 2);
}

// ── Whose untap step ────────────────────────────────────────────────────────

/// CR 502.3 — "doesn't untap during your untap step" and a Winter Orb leave a Seedborn Muse's untaps alone.
#[test]
fn cr_502_3_a_muse_on_their_step() {
    for (lock, seat) in [(catalog::winter_orb(), 1), (catalog::mist_of_stagnation(), 1), (catalog::sol_ring(), 1)] {
        let name = lock.name;
        let mut g = pod(2);
        ready(&mut g, 0, catalog::seedborn_muse());
        ready(&mut g, seat, lock);
        let mut mine: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::forest())).collect();
        mine.push(ready(&mut g, 0, catalog::basalt_monolith()));
        for &id in &mine {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(mine.iter().all(|&id| !tapped(&g, id)), "{name}");
        for &id in &mine {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        until(&mut g, 0, TurnStep::Upkeep);
        assert!(tapped(&g, mine[3]), "{name}");
    }
}

/// CR 500.11 — a Stonehorn Dignitary's "next combat phase" is the additional one.
#[test]
fn cr_500_11_the_next_combat_is_the_extra_one() {
    let mut g = pod(2);
    let aurelia = ready(&mut g, 0, catalog::aurelia_the_warleader());
    assert!(attack(&mut g, aurelia, 1));
    drain_stack(&mut g);
    script(&mut g, [DecisionAnswer::Target(crabomination::game::types::Target::Player(0))]);
    enters(&mut g, 1, catalog::stonehorn_dignitary());
    drain_stack(&mut g);
    let charged = g.players[0].skip_next_combat;
    assert_eq!(charged, 1, "{}", asked(&g));
    let mut combats = 0;
    while g.step != TurnStep::End {
        let was = g.step;
        g.perform_action(GameAction::PassPriority).unwrap();
        combats += u32::from(g.step == TurnStep::BeginCombat && was != g.step);
    }
    assert_eq!((combats, g.players[0].skip_next_combat), (0, 0));
}

// ── State-based actions ─────────────────────────────────────────────────────

/// CR 704.5h — deathtouch damage a Darksteel Plate saw through doesn't kill once the Plate has gone.
#[test]
fn cr_704_5h_since_the_last_check() {
    let mut g = pod(2);
    let (wurm, other) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
    let plate = ready(&mut g, 0, catalog::darksteel_plate());
    assert!(equip(&mut g, plate, wurm));
    let rats = ready(&mut g, 1, catalog::typhoid_rats());
    fight_out(&mut g, &[(wurm, 1)], &[(rats, wurm)]);
    assert!(on_board(&g, wurm));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(equip(&mut g, plate, other));
    settle(&mut g);
    assert!(on_board(&g, wurm));
}

/// CR 702.16n — a Spectra Ward removes no Aura, a bestowed one included.
#[test]
fn cr_702_16n_a_satyr_warded() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let satyr = bestow(&mut g, bear);
    drain_stack(&mut g);
    cast(&mut g, catalog::spectra_ward(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(satyr).unwrap().attached_to, Some(bear));
}

/// CR 702.103b — a bestowed Satyr is no creature as it enters: an Authority of the Consuls doesn't tap it.
#[test]
fn cr_702_103b_an_aura_enters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::authority_of_the_consuls());
    let satyr = bestow(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(satyr).unwrap().attached_to, Some(bear));
    assert!(!tapped(&g, satyr));
}

/// CR 608.3b — one whose host died in response resolves as the creature, for a Metallic Mimic to see.
#[test]
fn cr_608_3b_a_satyr_without_a_host() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mimic = ready(&mut g, 0, catalog::metallic_mimic());
    g.battlefield_find_mut(mimic).unwrap().chosen_creature_type = Some(CreatureType::Satyr);
    let satyr = bestow(&mut g, bear);
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!(count(&g, satyr, PLUS), 1);
}

/// CR 102.3 — Valentin exiles an opponent's dying creature, not a teammate's.
#[test]
fn cr_102_3_valentins_side() {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    ready(&mut g, 0, catalog::valentin_dean_of_the_vein());
    let bears: Vec<_> = (1..3).map(|s| ready(&mut g, s, catalog::grizzly_bears())).collect();
    for &b in &bears {
        destroy(&mut g, b);
    }
    assert!(in_graveyard(&g, 1, bears[0]) && exiled(&g, bears[1]));
}
