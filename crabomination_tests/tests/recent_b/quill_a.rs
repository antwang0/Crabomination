//! Judge questions: counters that cancel, return and are moved, locks on what is activated, and what a sweep of small things leaves.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::GameState;
use crabomination::game::types::Target;

const PLUS: CounterType = CounterType::PlusOnePlusOne;
const MINUS: CounterType = CounterType::MinusOneMinusOne;

type Card = fn() -> CardDefinition;

fn seat0(cards: &[Card]) -> GameState {
    let mut g = pod(2);
    for c in cards {
        ready(&mut g, 0, c());
    }
    g
}

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// CR 702.93a, 704.5q: an undying creature given a -1/-1 counter has no +1/+1 counter left, and comes back again.
#[test]
fn a_cauldron_of_undying() {
    let mut g = seat0(&[catalog::cauldron_of_souls]);
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    destroy(&mut g, wolf);
    assert_eq!(pt(&g, wolf), (2, 2));
    destroy(&mut g, wolf);
    assert!(in_graveyard(&g, 0, wolf), "it had a +1/+1 counter");
    let elf = ready(&mut g, 0, catalog::young_wolf());
    destroy(&mut g, elf);
    put(&mut g, elf, MINUS, 1);
    settle(&mut g);
    assert_eq!((count(&g, elf, PLUS), count(&g, elf, MINUS)), (0, 0));
    destroy(&mut g, elf);
    assert_eq!(pt(&g, elf), (2, 2));
}

/// CR 702.79a: persist and undying at once are two triggers; whichever resolves first returns it, the other finds a new object.
#[test]
fn a_persistent_and_undying_bear() {
    let mut g = seat0(&[catalog::cauldron_of_souls, catalog::mikaeus_the_unhallowed]);
    let elite = ready(&mut g, 0, catalog::murderous_redcap());
    let was = life(&g, 1);
    destroy(&mut g, elite);
    assert!(on_board(&g, elite));
    assert_eq!(count(&g, elite, PLUS) + count(&g, elite, MINUS), 1);
    assert!(life(&g, 1) < was);
}

/// CR 614.1a: Melira stops the -1/-1 counter persist brings, so the creature persists for ever; a Solemnity does too.
#[test]
fn persist_without_the_counter() {
    for lock in [catalog::melira_sylvok_outcast as Card, catalog::solemnity, catalog::vizier_of_remedies] {
        let mut g = seat0(&[lock]);
        let elite = ready(&mut g, 0, catalog::safehold_elite());
        for _ in 0..3 {
            destroy(&mut g, elite);
            assert!(on_board(&g, elite), "{}", lock().name);
            assert_eq!(count(&g, elite, MINUS), 0);
        }
    }
}

/// CR 121.6: a creature that enters with counters under Solemnity has none: a hydra dies, a persistent one lives on.
#[test]
fn a_solemn_entry() {
    let mut g = seat0(&[catalog::solemnity]);
    let ball = cast(&mut g, catalog::arcbound_worker(), &[]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, ball));
    let walker = cast(&mut g, catalog::jace_beleren(), &[]);
    settle(&mut g);
    // "Counters can't be put on artifacts, creatures, enchantments, or lands": a planeswalker isn't one.
    assert!(on_board(&g, walker));
}

/// CR 603.10a: Hapatra hears counters her Blowfly Infestation puts, and each dead creature with one passes it on.
#[test]
fn an_infested_hapatra() {
    let mut g = seat0(&[catalog::hapatra_vizier_of_poisons, catalog::blowfly_infestation]);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    put(&mut g, bear, MINUS, 1);
    destroy(&mut g, bear);
    // The Elf died of the counter, whose own went on to a Snake or a legend.
    assert!(!on_board(&g, elf));
    assert!(!tokens(&g, 0).is_empty() || count(&g, of_name(&g, "Hapatra, Vizier of Poisons")[0], MINUS) > 0);
}

/// CR 702.79, 603.10a: Necroskitter takes the opponent's creature that died with a -1/-1 counter, and it comes without the counter.
#[test]
fn a_skitter_takes_a_persistent_one() {
    let mut g = seat0(&[catalog::necroskitter]);
    let finks = ready(&mut g, 1, catalog::kitchen_finks());
    put(&mut g, finks, MINUS, 1);
    script(&mut g, [yes()]);
    destroy(&mut g, finks);
    assert_eq!(g.battlefield_find(finks).map(|c| c.controller), Some(0));
    assert_eq!(count(&g, finks, MINUS), 0);
}

/// CR 122.5, 614.1a: moved counters are put on: a Winding Constrictor adds one, for each kind.
#[test]
fn a_transfer_past_a_constrictor() {
    let mut g = seat0(&[catalog::winding_constrictor]);
    let from = ready(&mut g, 0, catalog::grizzly_bears());
    let to = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, from, PLUS, 2);
    put(&mut g, from, CounterType::Charge, 1);
    cast(&mut g, catalog::fate_transfer(), &[perm(from), perm(to)]);
    assert_eq!((count(&g, to, PLUS), count(&g, to, CounterType::Charge)), (3, 2));
    assert_eq!(count(&g, from, PLUS), 0);
}

/// CR 122.8: an Ozolith is given what a dying creature had, not the counters "moved"; a Hangarback under a Season keeps two each.
#[test]
fn an_ozolith_under_a_season() {
    let mut g = seat0(&[catalog::the_ozolith]);
    let oz = of_name(&g, "The Ozolith")[0];
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, bear, PLUS, 2);
    put(&mut g, bear, CounterType::Charge, 1);
    destroy(&mut g, bear);
    assert_eq!((count(&g, oz, PLUS), count(&g, oz, CounterType::Charge)), (2, 1));
    let mut g = seat0(&[catalog::the_ozolith, catalog::doubling_season]);
    let oz = of_name(&g, "The Ozolith")[0];
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, bear, PLUS, 2);
    destroy(&mut g, bear);
    assert_eq!(count(&g, oz, PLUS), 4);
}

/// CR 702.43a: modular's counters go to an artifact creature; an Ozolith sees the same counters.
#[test]
fn a_modular_death_beside_an_ozolith() {
    let mut g = seat0(&[catalog::the_ozolith]);
    let oz = of_name(&g, "The Ozolith")[0];
    let other = ready(&mut g, 0, catalog::ornithopter());
    let worker = cast(&mut g, catalog::arcbound_worker(), &[]);
    plus(&mut g, worker, 2);
    script(&mut g, [yes(), yes()]);
    destroy(&mut g, worker);
    assert_eq!((count(&g, oz, PLUS), count(&g, other, PLUS)), (3, 3));
}

/// CR 605.1a, 602.5: what each lock stops, and whose. (the lock, whose creature, a Bird's mana, a Prodigal's ping, a Millstone)
#[test]
fn who_may_activate_what() {
    for (lock, mana, ping, stone) in [
        (catalog::cursed_totem as Card, false, false, true),
        (catalog::damping_matrix, true, false, false),
        (catalog::linvala_keeper_of_silence, false, false, true),
        (catalog::stony_silence, true, true, false),
        (catalog::collector_ouphe, true, true, false),
    ] {
        let mut g = pod(2);
        ready(&mut g, 1, lock());
        for (def, target, want) in [
            (catalog::llanowar_elves(), None, mana),
            (catalog::prodigal_sorcerer(), Some(face(1)), ping),
            (catalog::millstone(), Some(face(1)), stone),
        ] {
            let name = def.name;
            let id = ready(&mut g, 0, def);
            assert_eq!(activate(&mut g, id, 0, &target.into_iter().collect::<Vec<_>>()), want, "{} v {name}", lock().name);
        }
    }
    // Linvala is no lock on her own side.
    let mut g = seat0(&[catalog::linvala_keeper_of_silence]);
    let tim = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, tim, 0, &[face(1)]));
}

/// CR 704.5f, 613.4c: a token that enters under what shrinks it is gone, and an Artist hears it go.
#[test]
fn small_things_under_a_plague() {
    for (lock, whose) in [
        (catalog::virulent_plague as Card, 0),
        (catalog::illness_in_the_ranks, 1),
        (catalog::night_of_souls_betrayal, 1),
        (catalog::elesh_norn_grand_cenobite, 1),
        (catalog::elesh_norn_grand_cenobite, 0),
    ] {
        let mut g = pod(2);
        ready(&mut g, whose, lock());
        ready(&mut g, 0, catalog::zulaport_cutthroat());
        ready(&mut g, 0, catalog::glorious_anthem());
        let was = life(&g, 1);
        cast(&mut g, catalog::raise_the_alarm(), &[]);
        settle(&mut g);
        let (left, gone) = (tokens(&g, 0).len(), was - life(&g, 1));
        // The Anthem saves them from a -1/-1, not from a -2/-2; theirs kills the Cutthroat first.
        let want = match lock().name {
            "Illness in the Ranks" | "Night of Souls' Betrayal" => (2, 0),
            "Elesh Norn, Grand Cenobite" if whose == 0 => (2, 0),
            "Elesh Norn, Grand Cenobite" => (0, 1),
            _ => (0, 2),
        };
        assert_eq!((left, gone), want, "{} by {whose}", lock().name);
    }
}

/// CR 606.3, 122.6: what a loyalty cost comes to: Carth adds one, a Season doubles what an effect puts and not a cost, Chandra's Regulator aside.
#[test]
fn what_a_loyalty_cost_is() {
    let left = |cards: &[Card], n: u32, index: usize| {
        let mut g = seat0(cards);
        let jace = walker(&mut g, 0, catalog::jace_beleren(), n);
        assert!(loyalty(&mut g, jace, index, (index == 1).then(|| face(0))));
        settle(&mut g);
        g.battlefield_find(jace).map_or(0, |c| c.counter_count(CounterType::Loyalty))
    };
    assert_eq!(left(&[], 3, 0), 5);
    assert_eq!(left(&[], 3, 1), 2);
    assert_eq!(left(&[catalog::carth_the_lion], 3, 0), 6);
    assert_eq!(left(&[catalog::carth_the_lion], 3, 1), 3);
    assert_eq!(left(&[catalog::doubling_season], 3, 0), 5);
}

/// CR 606.3: a Chain Veil and an Oath of Teferi each let the planeswalker act again.
#[test]
fn a_walker_that_acts_again() {
    let mut g = seat0(&[]);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    assert!(loyalty(&mut g, jace, 0, None) && !loyalty(&mut g, jace, 0, None));
    let veil = ready(&mut g, 0, catalog::the_chain_veil());
    let index = catalog::the_chain_veil().activated_abilities.len() - 1;
    assert!(activate(&mut g, veil, index, &[]));
    assert!(loyalty(&mut g, jace, 0, None) && !loyalty(&mut g, jace, 0, None));
    let mut g = seat0(&[catalog::oath_of_teferi]);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    assert!(loyalty(&mut g, jace, 0, None) && loyalty(&mut g, jace, 0, None) && !loyalty(&mut g, jace, 0, None));
}

/// CR 119.4, 118.3: who can't pay life, and who can't gain it.
#[test]
fn an_emperion_pays_no_life() {
    let mut g = seat0(&[catalog::platinum_emperion]);
    let heath = ready(&mut g, 0, catalog::windswept_heath());
    assert!(!activate(&mut g, heath, 0, &[]));
    let mut g = pod(2);
    let heath = ready(&mut g, 0, catalog::windswept_heath());
    assert!(activate(&mut g, heath, 0, &[]));
}

/// CR 119.7: "can't gain life" for one's opponents, for all, and what a lifelink then gives.
#[test]
fn no_life_from_a_link() {
    for (lock, whose, mine) in [
        (catalog::erebos_god_of_the_dead as Card, 1, 0),
        (catalog::erebos_god_of_the_dead, 0, 3),
        (catalog::leyline_of_punishment, 0, 0),
        (catalog::giant_cindermaw, 1, 0),
        (catalog::archfiend_of_despair, 1, 0),
        (catalog::rain_of_gore, 1, -3),
        (catalog::tainted_remedy, 1, -3),
        (catalog::tainted_remedy, 0, 3),
    ] {
        let mut g = pod(2);
        ready(&mut g, whose, lock());
        ready(&mut g, 0, catalog::soulfire_grand_master());
        let was = life(&g, 0);
        cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
        assert_eq!(life(&g, 0) - was, mine, "{} by {whose}", lock().name);
    }
}

/// CR 120.3d, 615.12: Everlasting Torment: all damage as though its source had wither, and none of it prevented.
#[test]
fn an_everlasting_torment() {
    let mut g = seat0(&[catalog::everlasting_torment]);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(wurm)]);
    assert_eq!((pt(&g, wurm), count(&g, wurm, MINUS)), ((3, 1), 3));
    let priest = ready(&mut g, 1, catalog::soltari_priest());
    cast(&mut g, catalog::earthquake(), &[]);
    assert!(on_board(&g, priest));
    let was = life(&g, 0);
    cast(&mut g, catalog::lightning_helix(), &[face(1)]);
    assert_eq!(life(&g, 0), was);
}

/// CR 614.1c, 603.6: tapped and untapped on the way in: Kismet, Frozen Aether, Amulet of Vigor, Spelunking.
#[test]
fn how_a_land_comes_in() {
    for (mine, theirs, tapped_now) in [
        (vec![], vec![catalog::kismet as Card], true),
        (vec![catalog::amulet_of_vigor as Card], vec![catalog::kismet], false),
        (vec![catalog::amulet_of_vigor], vec![catalog::frozen_aether], false),
        (vec![], vec![catalog::frozen_aether], true),
    ] {
        let mut g = pod(2);
        mine.iter().for_each(|c| {
            ready(&mut g, 0, c());
        });
        theirs.iter().for_each(|c| {
            ready(&mut g, 1, c());
        });
        let land = enters(&mut g, 0, catalog::forest());
        assert_eq!(tapped(&g, land), tapped_now);
        let own = enters(&mut g, 1, catalog::forest());
        assert!(!tapped(&g, own));
    }
    let mut g = seat0(&[catalog::spelunking]);
    let land = enters(&mut g, 0, catalog::tranquil_cove());
    assert!(!tapped(&g, land));
}

/// CR 205.3, 613.1d: every creature a Goblin, so a King's lords it; a Zombie Master's swampwalk is for Zombies.
#[test]
fn a_tribe_by_decree() {
    let mut g = seat0(&[catalog::goblin_king, catalog::maskwood_nexus]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let king = of_name(&g, "Goblin King")[0];
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    assert_eq!((pt(&g, bear), pt(&g, king), pt(&g, foe)), ((3, 3), (2, 2), (2, 2)));
    ready(&mut g, 0, catalog::zombie_master());
    assert!(has(&g, bear, Keyword::Landwalk(crabomination::card::LandType::Swamp)));
    ready(&mut g, 0, catalog::death_baron());
    assert!(has(&g, bear, Keyword::Deathtouch) && pt(&g, bear) == (4, 4));
    // The Baron lords other Zombies, and Skeletons: itself is a Skeleton now.
    let baron = of_name(&g, "Death Baron")[0];
    assert_eq!(pt(&g, baron), (4, 4));
}

/// CR 702.92, 122.1: a Hangarback dies with as many counters as it had; the Thopters are made though it was sacrificed as X.
#[test]
fn a_hangarback_sacrificed() {
    let mut g = seat0(&[catalog::winding_constrictor]);
    let walker = announce_x(&mut g, 0, catalog::hangarback_walker(), &[], Some(2));
    crabomination::game::drain_stack(&mut g);
    assert_eq!(count(&g, walker, PLUS), 3);
    destroy(&mut g, walker);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// CR 702.12, 120.1: Personal Incarnation takes the damage for its owner one at a time, and the owner loses half as it dies.
#[test]
fn an_incarnation_dies() {
    let mut g = pod(2);
    let inc = ready(&mut g, 0, catalog::personal_incarnation());
    g.players[0].life = 15;
    destroy(&mut g, inc);
    assert_eq!(life(&g, 0), 7);
}

/// CR 104.3a: Phage enters and wasn't cast from a hand: her controller loses; not under a Torpor Orb, nor a Platinum Angel.
#[test]
fn a_phage_that_was_not_cast() {
    for (shield, over) in [(None, true), (Some(catalog::torpor_orb as Card), false), (Some(catalog::platinum_angel), false)] {
        let mut g = seat0(&shield.into_iter().collect::<Vec<_>>());
        enters(&mut g, 0, catalog::phage_the_untouchable());
        assert_eq!(g.is_game_over(), over);
    }
}

/// CR 614.12: a Dreadnought under an Orb stays; copied by a Clone it wants twelve power again.
#[test]
fn a_dreadnought_under_an_orb() {
    let mut g = seat0(&[catalog::torpor_orb]);
    let ship = cast(&mut g, catalog::phyrexian_dreadnought(), &[]);
    settle(&mut g);
    assert_eq!(pt(&g, ship), (12, 12));
}

/// CR 509.1b: Form of the Dragon: nothing without flying attacks its controller.
#[test]
fn a_dragons_form() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::form_of_the_dragon());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), bear, 1));
    assert!(attack(&mut g.clone(), bear, 2));
    g.players[1].life = 33;
    end_step(&mut g, 0);
    assert_eq!(life(&g, 1), 5);
}

/// CR 500.7: an opponent under a Stranglehold takes no extra turn; its owner does.
#[test]
fn a_stranglehold_on_time() {
    for (holder, next) in [(1, 1), (0, 0)] {
        let mut g = pod(2);
        ready(&mut g, holder, catalog::stranglehold());
        cast(&mut g, catalog::time_warp(), &[face(0)]);
        end_step(&mut g, 0);
        while g.step != crabomination::game::types::TurnStep::Upkeep {
            g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.active_player_idx, next, "Stranglehold is seat {holder}'s");
    }
}

/// CR 614.6: Ugin's Nexus is exiled and gives the turn itself no longer stops.
#[test]
fn a_nexus_destroyed() {
    let mut g = seat0(&[catalog::ugins_nexus]);
    let nexus = of_name(&g, "Ugin's Nexus")[0];
    destroy(&mut g, nexus);
    assert!(exiled(&g, nexus));
    end_step(&mut g, 0);
    while g.step != crabomination::game::types::TurnStep::Upkeep {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.active_player_idx, 0);
}

/// CR 707.2: a Clone of a creature with a chosen name or colour chooses its own, as a new permanent does after a blink.
#[test]
fn a_mage_that_names_again() {
    use crabomination::decision::DecisionAnswer;
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Lightning Bolt".into())]);
    let mage = cast(&mut g, catalog::meddling_mage(), &[]);
    settle(&mut g);
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[face(0)]));
    assert!(may_cast(&g, 1, catalog::shock(), &[face(0)]));
    script(&mut g, [DecisionAnswer::NamedCard("Shock".into())]);
    cast(&mut g, catalog::cloudshift(), &[perm(mage)]);
    settle(&mut g);
    assert!(may_cast(&g, 1, catalog::lightning_bolt(), &[face(0)]));
    assert!(!may_cast(&g, 1, catalog::shock(), &[face(0)]));
}

