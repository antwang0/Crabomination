//! `decks::playtest_w`: convention promos and playtest cards.

use crabomination::card::{ArtifactSubtype, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, drain_stack};
use crabomination::mana::{ManaPool, Color};

use super::cmdr_kit::*;

#[test]
fn a_phoenix_raised_by_legends_wins() {
    let mut g = pod(2);
    let phoenix = ready(&mut g, 0, catalog::the_cinematic_phoenix());
    let legend = bury(&mut g, 0, catalog::isamaru_hound_of_konda());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g.clone(), phoenix, 0, &[perm(bear)]), "not legendary");
    assert!(activate(&mut g, phoenix, 0, &[perm(legend)]) && on_board(&g, legend));
    // Six of them, legendary or not, raise it; only six legends win.
    for legends in [5, 6] {
        let mut g = pod(2);
        let phoenix = bury(&mut g, 0, catalog::the_cinematic_phoenix());
        for i in 0..6 {
            let id = ready(&mut g, 0, catalog::grizzly_bears());
            if i < legends {
                g.battlefield_find_mut(id).unwrap().definition_make_mut().supertypes.push(crabomination::card::Supertype::Legendary);
                g.battlefield_find_mut(id).unwrap().definition_make_mut().name = ["A", "B", "C", "D", "E", "F"][i];
            }
        }
        assert!(activate(&mut g, phoenix, 1, &[]) && on_board(&g, phoenix));
        assert_eq!(g.game_over.is_some(), legends == 6);
    }
}

#[test]
fn optimus_prime_rolls_out() {
    let mut g = pod(2);
    let prime = ready(&mut g, 0, catalog::optimus_prime_inspiring_leader());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let delver = ready(&mut g, 0, catalog::delver_of_secrets());
    assert!(activate(&mut g, prime, 0, &[perm(delver)]));
    assert_eq!(pt(&g, delver), (3, 2));
    assert!(activate(&mut g, prime, 1, &[]));
    assert_eq!((pt(&g, prime), has(&g, bear, Keyword::Trample)), ((6, 6), true));
    let types = g.computed_permanent(prime).unwrap().subtypes().creature_types.clone();
    assert_eq!(types, [CreatureType::Construct]);
}

#[test]
fn a_legend_of_arena_counts_its_wizards() {
    let mut g = pod(2);
    let walker = on_top(&mut g, 0, catalog::jace_beleren());
    let saga = cast(&mut g, catalog::the_legend_of_arena(), &[]);
    assert_eq!((count(&g, saga, CounterType::Lore), tokens(&g, 0).len()), (1, 1));
    // One Wizard: {1} less this turn.
    let giant = hand(&mut g, 0, catalog::hill_giant());
    g.players[0].mana_pool = ManaPool::default();
    g.players[0].mana_pool.add(Color::Red, 3);
    let act = GameAction::CastSpell { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(act).is_ok());
    let advance = crabomination::effect::Effect::AddCounter {
        what: crabomination::effect::Selector::This, kind: CounterType::Lore, amount: crabomination::effect::Value::ONE,
    };
    resolve(&mut g, &advance, saga, 0);
    resolve(&mut g, &advance, saga, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, walker) && !on_board(&g, saga));
    assert_eq!(count(&g, walker, CounterType::Loyalty), 3 + 2);
}

#[test]
fn an_oracle_digs_from_the_command_zone() {
    let mut g = pod(2);
    let modo = hand(&mut g, 0, catalog::modo_the_gnarled_oracle());
    let card = g.players[0].hand.pop().unwrap();
    g.players[0].command.push(card);
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    hand(&mut g, 0, catalog::forest());
    let (held, deck) = (cards(&g, 0), g.players[1].library.len());
    assert!(activate_x(&mut g, modo, 1, &[Target::Player(1)], Some(2), None));
    assert_eq!((on_board(&g, bear), on_board(&g, wurm)), (true, false));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    assert_eq!((cards(&g, 0), g.players[1].library.len()), (held - 1, deck - 1));
}

#[test]
fn a_watercourse_is_worn_for_a_turn() {
    let mut g = pod(2);
    let water = enters(&mut g, 0, catalog::domesticated_watercourse());
    assert!(tapped(&g, water));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, water, 2, &[]));
    assert!(g.computed_permanent(water).unwrap().card_types().contains(&CardType::Artifact));
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: water, target: bear }).expect("equip {2}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(water).unwrap().attached_to, Some(bear));
    let held = cards(&g, 0);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(water).unwrap().attached_to, None);
}

#[test]
fn arteeoh_trades_and_copies() {
    let mut g = pod(2);
    let robot = ready(&mut g, 0, catalog::arteeoh_dread_scavenger());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let mox = ready(&mut g, 1, catalog::mox_pearl());
    script(&mut g, [yes()]);
    assert!(attack(&mut g, robot, 1));
    combat(&mut g);
    let owner = |id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((owner(ring), owner(mox)), (1, 0));
    let squirrel = tokens(&g, 0)[0];
    assert_eq!((named(&g, "Sol Ring"), pt(&g, squirrel)), (2, (1, 1)));
    let cp = g.computed_permanent(squirrel).unwrap();
    assert!(cp.colors.contains(Color::Green) && cp.card_types().contains(&CardType::Artifact), "in addition");
}

/// CR 118.9: an alternative cost, or none, is refused; a kicker, or an adventure's own cost, isn't one.
#[test]
fn a_referee_allows_only_mana_costs() {
    let play = |with: bool, f: &dyn Fn(&mut crabomination::game::GameState) -> bool| {
        let mut g = pod(2);
        if with { ready(&mut g, 1, catalog::htbr_racetrack_referee()); }
        f(&mut g)
    };
    let flashback = |g: &mut crabomination::game::GameState| {
        let id = bury(g, 0, catalog::firebolt());
        flood(g, 0);
        g.perform_action(GameAction::CastFlashback { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    let pitch = |g: &mut crabomination::game::GameState| {
        let bolt = hand(g, 1, catalog::island());
        let _ = bolt;
        let wrath = hand(g, 0, catalog::fireblast());
        for _ in 0..2 { ready(g, 0, catalog::mountain()); }
        g.perform_action(GameAction::CastSpellAlternative { card_id: wrath, pitch_card: None, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    let free = |g: &mut crabomination::game::GameState| {
        on_top(g, 0, catalog::grizzly_bears());
        cast(g, catalog::bloodbraid_elf(), &[]);
        named(g, "Grizzly Bears") == 1
    };
    let kicked = |g: &mut crabomination::game::GameState| {
        let id = hand(g, 0, catalog::burst_lightning());
        flood(g, 0);
        g.perform_action(GameAction::CastSpellKicked { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    let commander = |g: &mut crabomination::game::GameState, alternative: bool| {
        let id = g.seat_commanders(0, vec![catalog::ragavan_nimble_pilferer()])[0];
        flood(g, 0);
        g.perform_action(GameAction::CastFromCommandZone { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None, alternative, pitch_card: None }).is_ok()
    };
    assert!(play(true, &|g| commander(g, false)));
    for f in [&flashback as &dyn Fn(&mut crabomination::game::GameState) -> bool, &pitch, &free, &|g| commander(g, true)] {
        assert_eq!((play(false, f), play(true, f)), (true, false));
    }
    assert!(play(true, &kicked) && play(true, &|g| legal(g, catalog::grizzly_bears(), &[])));
}

/// CR 702.166: with Dan a creature is bargained away, and the bargained spell is copied.
#[test]
fn dan_bargains_with_anything() {
    let go = |dan: bool| {
        let mut g = pod(2);
        if dan { ready(&mut g, 0, catalog::dan_shrewd_trader()); }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let bolt = hand(&mut g, 0, catalog::torch_the_tower());
        flood(&mut g, 0);
        let foe = ready(&mut g, 1, catalog::craw_wurm());
        let ok = g.perform_action(GameAction::CastSpellBargain {
            card_id: bolt, sacrifice: Some(bear), target: Some(perm(foe)), additional_targets: vec![], mode: None, x_value: None,
        }).is_ok();
        let spells = g.stack.len();
        drain_stack(&mut g);
        (ok, spells, on_board(&g, foe))
    };
    // Three damage twice is a dead 6/4.
    assert_eq!((go(false).0, go(true)), (false, (true, 2, false)));
}

/// CR 601.2c: a player who is a Flagbearer is chosen by their opponents when a target may be a player.
#[test]
fn an_enrolled_player_is_a_flagbearer() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::enroll_in_the_coalition());
    let (bear, mine) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!legal(&g, catalog::lightning_bolt(), &[perm(bear)]) && !legal(&g, catalog::lightning_bolt(), &[Target::Player(2)]));
    assert!(legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
    assert!(legal(&g, catalog::giant_growth(), &[perm(mine)]), "no player can be its target");
    // What aims itself aims there.
    let raider = enters(&mut g, 0, catalog::flametongue_kavu());
    assert!(on_board(&g, raider));
    let was = life(&g, 1);
    let pinger = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(!activate(&mut g.clone(), pinger, 0, &[Target::Player(2)]));
    assert!(activate(&mut g, pinger, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), was - 1);
}

#[test]
fn what_is_warped_is_suspended_too() {
    let mut g = pod(2);
    let frie = ready(&mut g, 0, catalog::frie_displaced_in_time());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &crabomination::effect::Effect::GrantWarpThisTurn {
        what: crabomination::effect::Selector::ExactObjects(vec![bear]), cost: catalog::ornithopter().cost,
    }, frie, 0);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: bear, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).unwrap();
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(exiled(&g, bear));
    let time = |g: &crabomination::game::GameState| g.exile.iter().find(|c| c.id == bear).map(|c| c.counter_count(CounterType::Time));
    assert_eq!(time(&g), Some(3));
    // Exiled any other way, it isn't.
    let other = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(other)]);
    assert_eq!(g.exile.iter().find(|c| c.id == other).map(|c| c.counter_count(CounterType::Time)), Some(0));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(time(&g), Some(2));
}

#[test]
fn a_countess_hammers_nails() {
    let mut g = pod(2);
    let countess = ready(&mut g, 0, catalog::the_countess_of_counterspells());
    script(&mut g, [yes()]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    let nail = tokens(&g, 0)[0];
    assert!(in_graveyard(&g, 0, bear) && !on_board(&g, bear));
    let cp = g.computed_permanent(nail).unwrap();
    assert_eq!((cp.card_types().to_vec(), cp.subtypes().artifact_subtypes.to_vec()), (vec![CardType::Artifact], vec![ArtifactSubtype::Nail]));
    assert!(cp.subtypes().creature_types.is_empty());
    // An instant is no permanent spell.
    script(&mut g, [yes()]);
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (was - 3, 1));
    let foe = |g: &mut crabomination::game::GameState| {
        let bolt = hand(g, 1, catalog::lightning_bolt());
        flood(g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
        bolt
    };
    let mut h = g.clone();
    let bolt = foe(&mut h);
    assert!(!activate(&mut h, countess, 0, &[perm(bolt)]), "one Nail");
    for _ in 0..9 { script(&mut g, [yes()]); cast(&mut g, catalog::grizzly_bears(), &[]); }
    let was = life(&g, 0);
    let bolt = foe(&mut g);
    assert!(activate(&mut g, countess, 0, &[perm(bolt)]));
    assert_eq!(life(&g, 0), was);
}
