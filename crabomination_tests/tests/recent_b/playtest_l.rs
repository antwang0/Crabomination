//! `decks::playtest_l` — hosts and augments, combined as one creature (`game/augment.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{GameAction, GameState, Target, TurnStep, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// Seat 0 augments `host` with `augment` from hand.
fn combine(g: &mut GameState, augment: CardDefinition, host: CardId) -> CardId {
    let card = hand(g, 0, augment);
    assert!(activate(g, card, 0, &[perm(host)]));
    drain_stack(g);
    card
}

fn name(g: &GameState, id: CardId) -> String {
    g.battlefield_find(id).unwrap().definition.name.to_string()
}

#[test]
fn two_cards_make_one_creature() {
    let mut g = pod(2);
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    let shark = combine(&mut g, catalog::half_shark_half(), camel);
    assert!(!in_hand(&g, 0, shark));
    assert_eq!((name(&g, camel), pt(&g, camel)), ("Half-Shark, Half-Camel".to_string(), (6, 6)));
    let c = g.computed_permanent(camel).unwrap();
    assert!([CreatureType::Shark, CreatureType::Camel].iter().all(|t| c.subtypes().creature_types.contains(t)));
    assert!(c.colors.contains(&Color::White) && c.colors.contains(&Color::Blue));
    // "At the beginning of your upkeep, creatures you control get +1/+1", and not as it enters.
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(pt(&g, camel), (7, 7));
    // No longer a host: a second augment has nothing to hold on to.
    let robo = hand(&mut g, 0, catalog::robo());
    assert!(!activate(&mut g, robo, 0, &[perm(camel)]));
    // Both cards go together.
    destroy(&mut g, camel);
    assert!(in_graveyard(&g, 0, camel) && in_graveyard(&g, 0, shark));
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Shaggy Camel").count(), 1);
}

#[test]
fn an_augment_waits_in_hand_for_a_host() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let kitten = ready(&mut g, 0, catalog::adorable_kitten());
    let rhino = hand(&mut g, 0, catalog::rhino());
    assert!(!activate(&mut g, rhino, 0, &[perm(bear)]), "no host");
    g.active_player_idx = 1;
    assert!(!activate(&mut g, rhino, 0, &[perm(kitten)]), "as a sorcery");
    let ninja = hand(&mut g, 0, catalog::ninja());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: ninja,
        ability_index: 0,
        target: Some(perm(kitten)),
        x_value: None,
        additional_targets: vec![],
        mode: None,
    })
    .expect("the Ninja's at any time");
    // The host gone in response, the card stays in hand.
    destroy(&mut g, kitten);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, ninja));
}

#[test]
fn a_combined_creature_reloads_as_one() {
    let mut g = pod(2);
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    combine(&mut g, catalog::humming(), camel);
    let back: GameState = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!((name(&back, camel), pt(&back, camel)), ("Humming-Camel".to_string(), (5, 6)));
    assert!(has(&back, camel, Keyword::Flying) && has(&back, camel, Keyword::Augment));
}

/// What each host does as it enters, and what it holds of it.
#[test]
fn hosts_enter() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::DieRoll(5)]);
    enters(&mut g, 0, catalog::adorable_kitten());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 25);
    script(&mut g, [DecisionAnswer::DieRoll(4)]);
    let kangaroo = enters(&mut g, 0, catalog::mother_kangaroo());
    drain_stack(&mut g);
    assert_eq!(pt(&g, kangaroo), (5, 5));
    let was = life(&g, 1);
    script(&mut g, [DecisionAnswer::DieRoll(6)]);
    enters(&mut g, 0, catalog::big_boa_constrictor());
    drain_stack(&mut g);
    assert_eq!(was - life(&g, 1), 6);
    let library = g.players[1].library.len();
    script(&mut g, [DecisionAnswer::Target(Target::Player(1)), DecisionAnswer::DieRoll(3)]);
    enters(&mut g, 0, catalog::numbing_jellyfish());
    drain_stack(&mut g);
    assert_eq!(library - g.players[1].library.len(), 3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::DieRoll(4)]);
    enters(&mut g, 0, catalog::feisty_stegosaurus());
    drain_stack(&mut g);
    assert!(!on_board(&g, wurm));
}

#[test]
fn hosts_that_answer_something() {
    for (card, foe) in [
        (catalog::bumbling_pangolin as fn() -> CardDefinition, catalog::sol_ring as fn() -> CardDefinition),
        (catalog::stinging_scorpion, catalog::llanowar_elves),
        (catalog::angelic_rocket, catalog::craw_wurm),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, foe());
        script(&mut g, [yes()]);
        enters(&mut g, 0, card());
        drain_stack(&mut g);
        assert!(!on_board(&g, id), "{}", card().name);
    }
    let mut g = pod(2);
    let held = hand(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, catalog::dirty_rat());
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, held));
}

#[test]
fn hosts_that_help_you() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::mer_man());
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
    enters(&mut g, 0, catalog::gnome_made_engine());
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 1);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::voracious_vacuum());
    drain_stack(&mut g);
    let grown: u32 = g.battlefield.iter().map(|c| c.counter_count(CounterType::PlusOnePlusOne)).sum();
    assert!(grown == 1 && on_board(&g, bear));
    let tired = ready(&mut g, 0, catalog::craw_wurm());
    g.battlefield_find_mut(tired).unwrap().tapped = true;
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::eager_beaver());
    drain_stack(&mut g);
    assert!(!tapped(&g, tired));
    let forest = on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(forest))]);
    enters(&mut g, 0, catalog::wild_crocodile());
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, forest));
    let junk = hand(&mut g, 0, catalog::shock());
    let held = cards(&g, 0);
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![junk])]);
    enters(&mut g, 0, catalog::common_iguana());
    drain_stack(&mut g);
    assert_eq!((in_graveyard(&g, 0, junk), cards(&g, 0)), (true, held));
    let monkey = bury(&mut g, 0, catalog::monkey());
    enters(&mut g, 0, catalog::labro_bot());
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, monkey), "a card with augment");
}

#[test]
fn ordinary_pony_blinks_once_a_turn() {
    let mut g = pod(2);
    let rat = ready(&mut g, 0, catalog::craw_wurm());
    g.battlefield_find_mut(rat).unwrap().entered_turn = None;
    g.battlefield_find_mut(rat).unwrap().tapped = true;
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::ordinary_pony());
    drain_stack(&mut g);
    assert!(!tapped(&g, rat));
}

#[test]
fn strutting_turkey_raises_or_combines() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::strutting_turkey());
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    let bat = bury(&mut g, 0, catalog::bat());
    let turkey = enters(&mut g, 0, catalog::strutting_turkey());
    drain_stack(&mut g);
    assert!(!in_graveyard(&g, 0, bat) && !on_board(&g, bat));
    let made = g.battlefield.iter().filter(|c| c.definition.name == "Bat-Turkey").count();
    assert_eq!(made, 1);
    let _ = turkey;
}

/// Each augment's condition, before the Camel's "creatures you control get +1/+1".
#[test]
fn augment_conditions() {
    let camel = |g: &mut GameState, augment: CardDefinition| {
        let id = ready(g, 0, catalog::shaggy_camel());
        combine(g, augment, id);
        id
    };
    // Whenever you're dealt damage.
    let mut g = pod(2);
    let c = camel(&mut g, catalog::half_kitten_half());
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (5, 6));
    // Whenever a nontoken creature enters; a nontoken creature of yours dies; a land of yours enters.
    let mut g = pod(2);
    let c = camel(&mut g, catalog::half_squirrel_half());
    enters(&mut g, 1, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (3, 4));
    let mut g = pod(2);
    let c = camel(&mut g, catalog::monkey());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (6, 6));
    let mut g = pod(2);
    let c = camel(&mut g, catalog::serpentine());
    enters(&mut g, 0, catalog::forest());
    drain_stack(&mut g);
    assert_eq!((name(&g, c), pt(&g, c)), ("Serpentine Camel".to_string(), (7, 7)));
    // {5}, and {2}{B} with a creature card out of the graveyard.
    let mut g = pod(2);
    let c = camel(&mut g, catalog::steam_powered());
    assert!(activate(&mut g, c, 0, &[]));
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (4, 8));
    assert!(g.computed_permanent(c).unwrap().card_types().contains(&CardType::Artifact));
    let mut g = pod(2);
    let c = camel(&mut g, catalog::zombified());
    assert!(!activate(&mut g, c, 0, &[]));
    let fuel = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, c, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((pt(&g, c), exiled(&g, fuel)), ((6, 6), true));
}

#[test]
fn zombified_rises_from_the_graveyard() {
    let mut g = pod(2);
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    let z = bury(&mut g, 0, catalog::zombified());
    assert!(activate(&mut g, z, 1, &[perm(camel)]));
    drain_stack(&mut g);
    assert_eq!(name(&g, camel), "Zombified Camel");
}

#[test]
fn augment_conditions_in_combat() {
    let mut g = pod(2);
    let c = ready(&mut g, 0, catalog::shaggy_camel());
    combine(&mut g, catalog::ninja(), c);
    assert!(attack(&mut g, c, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (5, 4));
    let mut g = pod(2);
    let c = ready(&mut g, 0, catalog::shaggy_camel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    combine(&mut g, catalog::humming(), c);
    assert!(attack_all(&mut g, &[(c, 1), (bear, 1)]));
    drain_stack(&mut g);
    assert_eq!((pt(&g, c), pt(&g, bear)), ((6, 7), (3, 3)));
    let mut g = pod(2);
    let c = ready(&mut g, 0, catalog::shaggy_camel());
    combine(&mut g, catalog::rhino(), c);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(crabomination::game::GameAction::PassPriority).unwrap();
    }
    assert!(block(&mut g, &[(c, bear)]));
    drain_stack(&mut g);
    assert_eq!(pt(&g, c), (5, 8));
}

#[test]
fn augment_conditions_at_the_end_step() {
    type Setup = fn(&mut GameState);
    let table: [(fn() -> CardDefinition, (i32, i32), Setup); 4] = [
        (catalog::bat, (4, 4), |g| {
            cast(g, catalog::lightning_bolt(), &[Target::Player(1)]);
        }),
        (catalog::half_orc_half, (6, 4), |g| {
            cast(g, catalog::shock(), &[Target::Player(1)]);
        }),
        (catalog::multi_headed, (7, 7), |g| {
            enters(g, 0, catalog::adorable_kitten());
        }),
        (catalog::robo, (4, 4), |g| {
            cast(g, catalog::sol_ring(), &[]);
        }),
    ];
    for (augment, size, makes_it) in table {
        for met in [false, true] {
            let mut g = pod(2);
            let c = ready(&mut g, 0, catalog::shaggy_camel());
            combine(&mut g, augment(), c);
            if met {
                makes_it(&mut g);
                drain_stack(&mut g);
            }
            end_step(&mut g, 0);
            drain_stack(&mut g);
            let extra = i32::from(met);
            assert_eq!(pt(&g, c), (size.0 + extra, size.1 + extra), "{}, {met}", augment().name);
        }
    }
}

/// The host an opponent controls stays theirs, augmented or not.
#[test]
fn anyones_host_will_do() {
    let mut g = pod(2);
    let rat = ready(&mut g, 1, catalog::dirty_rat());
    combine(&mut g, catalog::multi_headed(), rat);
    let c = g.battlefield_find(rat).unwrap();
    assert_eq!((c.controller, pt(&g, rat)), (1, (5, 5)));
}
