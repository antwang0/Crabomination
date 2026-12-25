//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 2.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector, ZoneDest};
use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// `attacker` attacks seat 1; its triggers wait on the stack.
fn declare(g: &mut GameState, attacker: CardId) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).unwrap();
}

/// Seat 1's `blocker` blocks `attacker`; the triggers wait on the stack.
fn declare_block(g: &mut GameState, blocker: CardId, attacker: CardId) {
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
}

fn cast_waiting(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let card_id = hand(g, seat, def);
    flood(g, seat);
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    card_id
}

fn exile(g: &mut GameState, id: CardId, seat: usize) {
    resolve(g, &Effect::Move { what: Selector::This, to: ZoneDest::Exile }, id, seat);
}

/// Ogre-Head Helm's "if you do": what connected is gone, so the hand stays.
#[test]
fn ogre_head_helm_wheels_only_for_a_sacrifice() {
    for equipped in [false, true] {
        let mut g = pod(2);
        let helm = ready(&mut g, 0, catalog::ogre_head_helm());
        let host = ready(&mut g, 0, bear());
        let hit = if equipped { host } else { helm };
        if equipped {
            g.battlefield_find_mut(helm).unwrap().attached_to = Some(host);
        }
        let kept = hand(&mut g, 0, catalog::island());
        script(&mut g, [yes()]);
        assert!(attack(&mut g, hit, 1));
        while g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        destroy(&mut g, hit);
        assert!(in_hand(&g, 0, kept), "equipped: {equipped}");
        assert_eq!(cards(&g, 0), 1);
    }
}

/// Dead-Iron Sledge destroys the pair that met, though it has moved on by then.
#[test]
fn dead_iron_sledge_remembers_who_met() {
    let mut g = pod(2);
    let sledge = ready(&mut g, 0, catalog::dead_iron_sledge());
    let attacker = ready(&mut g, 0, bear());
    let bystander = ready(&mut g, 0, bear());
    let blocker = ready(&mut g, 1, catalog::hill_giant());
    g.battlefield_find_mut(sledge).unwrap().attached_to = Some(attacker);
    assert!(attack(&mut g, attacker, 1));
    declare_block(&mut g, blocker, attacker);
    g.battlefield_find_mut(sledge).unwrap().attached_to = Some(bystander);
    drain_stack(&mut g);
    assert!(!on_board(&g, attacker) && !on_board(&g, blocker) && on_board(&g, bystander));
}

/// Spiny Starfish has to be there as the end step begins, and what regenerates it later is too late.
#[test]
fn spiny_starfish_counts_as_the_end_step_begins() {
    let regenerate = |g: &mut GameState, star: CardId| {
        assert!(activate(g, star, 0, &[]));
        destroy(g, star);
        assert!(on_board(g, star));
    };
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::spiny_starfish());
    regenerate(&mut g, star);
    exile(&mut g, star, 0);
    until(&mut g, 0, TurnStep::End);
    assert_eq!(named(&g, "Starfish"), 0);

    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::spiny_starfish());
    end_step(&mut g, 0);
    regenerate(&mut g, star);
    until(&mut g, 1, TurnStep::End);
    assert_eq!(named(&g, "Starfish"), 0);
}

/// CR 603.12 — "when you mill": Saruman of Many Colors and Sigil of Myrkul do nothing over empty libraries.
#[test]
fn an_empty_library_mills_nothing_to_trigger_on() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::saruman_of_many_colors());
    while g.players[1].library.pop().is_some() {}
    let theirs = bury(&mut g, 1, catalog::lightning_strike());
    script(&mut g, [yes(), yes()]);
    for _ in 0..2 {
        cast(&mut g, catalog::lightning_strike(), &[Target::Player(1)]);
    }
    assert!(in_graveyard(&g, 1, theirs));
    assert_eq!(life(&g, 1), 14);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::sigil_of_myrkul());
    let grown = ready(&mut g, 0, bear());
    while g.players[0].library.pop().is_some() {}
    for _ in 0..4 {
        bury(&mut g, 0, bear());
    }
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, grown), (2, 2));
}

/// Celestial Gatekeeper may target itself, but is exiled before anything returns.
#[test]
fn celestial_gatekeeper_never_returns_itself() {
    let mut g = pod(2);
    let warden = ready(&mut g, 0, catalog::soul_warden());
    let keeper = ready(&mut g, 0, catalog::celestial_gatekeeper());
    let before = life(&g, 0);
    destroy(&mut g, keeper);
    assert!(on_board(&g, warden) && exiled(&g, keeper));
    assert_eq!(life(&g, 0), before);
}

/// Void Stalker, stolen, is shuffled into its owner's library.
#[test]
fn a_stolen_void_stalker_shuffles_its_owners_library() {
    assert!((0..8).any(|seed| {
        let mut g = pod(2);
        g.rng.reseed(seed);
        let stalker = ready(&mut g, 1, catalog::void_stalker());
        g.battlefield_find_mut(stalker).unwrap().controller = 0;
        let mine = ready(&mut g, 0, bear());
        assert!(activate(&mut g, stalker, 0, &[perm(mine)]));
        let library = &g.players[1].library;
        assert!(library.iter().any(|c| c.id == stalker));
        library.iter().next().unwrap().id != stalker
    }));
}

/// Sphinx-Bone Wand gone before its trigger resolves takes no counter and deals no damage.
#[test]
fn sphinx_bone_wand_gone_deals_nothing() {
    let mut g = pod(2);
    let wand = ready(&mut g, 0, catalog::sphinx_bone_wand());
    g.battlefield_find_mut(wand).unwrap().counters.insert(CounterType::Charge, 2);
    script(&mut g, [yes()]);
    cast_waiting(&mut g, 0, catalog::lightning_strike(), Some(Target::Player(1)));
    destroy(&mut g, wand);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 17));
}

/// Damping Engine lets only the player it holds back sacrifice to it.
#[test]
fn damping_engine_is_no_sacrifice_outlet() {
    let mut g = pod(3);
    let engine = ready(&mut g, 1, catalog::damping_engine());
    let mine = ready(&mut g, 0, bear());
    assert!(!activate(&mut g, engine, 0, &[]));
    assert!(on_board(&g, mine));
    ready(&mut g, 0, bear());
    assert!(activate(&mut g, engine, 0, &[]));
}

/// Dragonlord Kolaghan looks at the graveyard as the spell is cast, and not again.
#[test]
fn dragonlord_kolaghan_reads_the_graveyard_as_it_triggers() {
    for (there, after) in [(true, 10), (false, 20)] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::dragonlord_kolaghan());
        if there {
            let namesake = bury(&mut g, 1, bear());
            cast_waiting(&mut g, 1, bear(), None);
            exile(&mut g, namesake, 1);
        } else {
            cast_waiting(&mut g, 1, bear(), None);
            bury(&mut g, 1, bear());
            drain_stack(&mut g);
        }
        assert_eq!(life(&g, 1), after, "in the graveyard as cast: {there}");
    }
}

/// Porphyry Nodes: tied with an indestructible creature, the other one is destroyed.
#[test]
fn porphyry_nodes_passes_over_an_indestructible_tie() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::porphyry_nodes());
    let thopter = ready(&mut g, 0, catalog::ornithopter());
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    upkeep(&mut g, 0);
    assert!(!on_board(&g, thopter) && on_board(&g, myr));
}

/// Chandra, Pyromaster's ultimate copies only a card this activation exiled.
#[test]
fn chandra_pyromaster_forgets_an_earlier_ultimate() {
    let mut g = pod(2);
    let chandra = ready(&mut g, 0, catalog::chandra_pyromaster());
    g.battlefield_find_mut(chandra).unwrap().counters.insert(CounterType::Loyalty, 8);
    let old = g.add_card_to_exile(0, catalog::lightning_bolt());
    g.exile.iter_mut().find(|c| c.id == old).unwrap().exiled_with = Some(chandra);
    script(&mut g, [yes(), yes(), yes()]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: chandra, ability_index: 2, target: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 20);
}

/// Impetuous Protege's X is 0 when the greatest power is negative (CR 107.1b).
#[test]
fn impetuous_protege_never_shrinks() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, bear());
    cast(&mut g, catalog::disorient(), &[perm(theirs)]);
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    let protege = ready(&mut g, 0, catalog::impetuous_protege());
    assert!(attack(&mut g, protege, 1));
    assert_eq!(pt(&g, protege), (0, 4));
}

/// Ib Halfheart: a Goblin that left before the trigger resolved wasn't sacrificed, so it deals nothing.
#[test]
fn ib_halfheart_needs_the_goblin_to_sacrifice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ib_halfheart_goblin_tactician());
    let goblin = ready(&mut g, 0, catalog::goblin_piker());
    let blocker = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, goblin, 1));
    declare_block(&mut g, blocker, goblin);
    destroy(&mut g, goblin);
    assert!(on_board(&g, blocker));
}

/// Eumidian Wastewaker: a defending player with no hand has to sacrifice.
#[test]
fn eumidian_wastewaker_takes_a_permanent_from_an_empty_hand() {
    let mut g = pod(2);
    let waker = ready(&mut g, 0, catalog::eumidian_wastewaker());
    hand(&mut g, 0, bear());
    let land = ready(&mut g, 1, catalog::island());
    assert!(attack(&mut g, waker, 1));
    assert!(in_graveyard(&g, 1, land));
}

/// Brood of Cockroaches watches for *your* graveyard: a stolen one goes to its owner's.
#[test]
fn a_stolen_brood_of_cockroaches_costs_nothing() {
    let mut g = pod(2);
    let brood = ready(&mut g, 1, catalog::brood_of_cockroaches());
    g.battlefield_find_mut(brood).unwrap().controller = 0;
    destroy(&mut g, brood);
    until(&mut g, 0, TurnStep::End);
    assert!(in_graveyard(&g, 1, brood));
    assert_eq!(life(&g, 0), 20);
}

/// CR 603.4 — the Young Hero Role's "if its toughness is 3 or less" is asked again on resolution.
#[test]
fn young_hero_asks_its_toughness_twice() {
    let mut g = pod(2);
    let veteran = ready(&mut g, 0, catalog::embereth_veteran());
    let hero = ready(&mut g, 0, bear());
    assert!(activate(&mut g, veteran, 0, &[perm(hero)]));
    declare(&mut g, hero);
    g.battlefield_find_mut(hero).unwrap().counters.insert(CounterType::PlusOnePlusOne, 2);
    drain_stack(&mut g);
    assert_eq!(count(&g, hero, CounterType::PlusOnePlusOne), 2);
}
