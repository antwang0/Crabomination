//! Functionality tests for the March of the Machine **Battle — Siege** batch
//! and the CR 310 battle rules (defense counters, protector, attack-your-own,
//! defeat → transform).

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::game::types::{Attack, AttackTarget, TurnStep};
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::mana::Color;

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

/// Seed a battle the way its ETB would (3 defense, protected by the opponent),
/// returning the battle id. A bare-bones 6/6 attacker for player 0 is also
/// created and de-sicked.
fn seeded_battle_and_attacker(g: &mut GameState, def_fac: fn() -> crabomination::card::CardDefinition,
    defense: u32) -> (CardId, CardId) {
    let battle = g.add_card_to_battlefield(0, def_fac());
    {
        let b = g.battlefield_find_mut(battle).unwrap();
        b.counters.insert(CounterType::Defense, defense);
        b.protected_by = Some(1);
    }
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    (battle, atk)
}

/// A Siege cast from hand enters with its printed defense counters, a protector
/// (the lone opponent), and resolves its ETB (Zendikar ramps two basics).
#[test]
fn siege_enters_with_defense_and_protector() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let f1 = g.add_card_to_library(0, catalog::forest());
    let f2 = g.add_card_to_library(0, catalog::forest());
    let battle = g.add_card_to_hand(0, catalog::invasion_of_zendikar());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(f1)),
        DecisionAnswer::Search(Some(f2)),
    ]));
    g.perform_action(GameAction::CastSpell {
        card_id: battle, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Invasion of Zendikar");
    drain_stack(&mut g);
    let b = g.battlefield_find(battle).expect("battle on the battlefield");
    assert_eq!(b.counter_count(CounterType::Defense), 3, "enters with 3 defense");
    assert_eq!(b.protected_by, Some(1), "the lone opponent protects it");
    let forests = g.battlefield.iter().filter(|c| c.controller == 0
        && c.definition.name == "Forest").count();
    assert_eq!(forests, 2, "ETB ramped two basics onto the battlefield");
}

/// Attacking your own battle removes defense counters equal to the damage; a
/// non-lethal hit leaves it in play with fewer counters.
#[test]
fn attacking_own_battle_removes_defense() {
    let mut g = two_player_game();
    let (battle, atk) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_zendikar, 5);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Battle(battle),
    }])).expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("opponent declines to block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    let b = g.battlefield_find(battle).expect("battle survives a non-lethal hit");
    assert_eq!(b.counter_count(CounterType::Defense), 3, "2 damage removed 2 of 5 defense");
}

/// Removing the last defense counter defeats the Siege: it's exiled and its
/// transformed back face enters under its controller's control.
#[test]
fn defeated_siege_transforms_to_back() {
    let mut g = two_player_game();
    let (battle, atk) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_zendikar, 2);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Battle(battle),
    }])).expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    // The defeated Siege is exiled and re-enters transformed (same engine id,
    // a new game object): the back face is now what's on the battlefield.
    let back = g.battlefield_find(battle).expect("the transformed back face is in play");
    assert_eq!(back.definition.name, "Awakened Skyclave", "transformed into its back face");
    assert!(back.transformed, "showing the back face");
    assert_eq!(back.controller, 0, "under the Siege controller's control");
    assert!(back.summoning_sick, "entered as a new object");
}

/// CR 508.4 — a player can't attack a battle they protect.
#[test]
fn cannot_attack_battle_you_protect() {
    let mut g = two_player_game();
    // The opponent's Siege, protected by the active player (a Siege's
    // protector is an opponent of its controller, CR 310.11a).
    let battle = g.add_card_to_battlefield(1, catalog::invasion_of_zendikar());
    {
        let b = g.battlefield_find_mut(battle).unwrap();
        b.counters.insert(CounterType::Defense, 3);
        b.protected_by = Some(0); // the active player protects it
    }
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    let res = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Battle(battle),
    }]));
    assert!(res.is_err(), "you can't attack a battle you protect");
}

/// CR 301.7 — Aetherwing, Golden-Scale Flagship (the back of Invasion of
/// Kaladesh) is a **Vehicle**, so it is not a creature until it is crewed, and
/// its power is the artifacts its controller controls (itself included). It
/// shipped as a plain 4/4 `Artifact Creature`: attacking the turn it flipped
/// in, and in range of every creature-only removal spell. Found by
/// `audit_printed_body`'s back-face column.
#[test]
fn aetherwing_is_an_uncrewed_vehicle_whose_power_counts_artifacts() {
    use crabomination::card::{CardType, Keyword};
    let mut g = two_player_game();
    let back = *catalog::invasion_of_kaladesh().back_face.expect("has a back face");
    let ship = g.add_card_to_battlefield(0, back);
    let pre = g.computed_permanent(ship).unwrap();
    assert!(!pre.card_types().contains(&CardType::Creature), "uncrewed = not a creature");
    assert!(pre.keywords().contains(&Keyword::Crew(1)), "Crew 1");
    assert_eq!(pre.power, 1, "one artifact on the battlefield: itself");

    // A second artifact, and the dynamic power follows it.
    g.add_card_to_battlefield(0, catalog::azorius_signet());
    assert_eq!(g.computed_permanent(ship).unwrap().power, 2, "power = artifacts you control");

    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: ship, crew_creatures: vec![bear] })
        .expect("crew 1 satisfied by a 2/2");
    drain_stack(&mut g);
    let post = g.computed_permanent(ship).unwrap();
    assert!(post.card_types().contains(&CardType::Creature), "crewed = creature");
    assert_eq!((post.power, post.toughness), (2, 4));
}

/// CR 707.9b — Lazotep Convert enters (via the defeated Siege's flicker) as a
/// copy of a creature card in a graveyard, "except it's a 4/4 black Zombie in
/// addition to its other colors and types": the copied name and color stay,
/// the base P/T is 4/4, and black and Zombie are added.
#[test]
fn lazotep_convert_copies_a_graveyard_creature_as_a_black_zombie() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(1, catalog::serra_angel());
    let (battle, atk) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_amonkhet, 2);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Battle(battle),
    }])).expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    let back = g.battlefield_find(battle).expect("the back face is in play");
    assert_eq!(back.definition.name, "Serra Angel", "a copy of the graveyard creature");
    assert!(back.definition.has_creature_type(crabomination::card::CreatureType::Zombie), "a Zombie in addition");
    assert!(back.definition.has_creature_type(crabomination::card::CreatureType::Angel), "still an Angel");
    let cp = g.computed_permanent(battle).expect("computed");
    assert_eq!((cp.power, cp.toughness), (4, 4), "the copy exception sets 4/4");
    assert!(cp.colors.contains(Color::White) && cp.colors.contains(Color::Black), "white and black");
}

/// CR 310.6 / 510.2 — combat damage to a battle is combat damage: an
/// "or battle" trigger (Beamtown Beatstick's Treasure) and a recipient-agnostic
/// "deals combat damage" one (Drinker of Sorrow's sacrifice) both fire off a
/// hit on a Siege, where neither used to.
#[test]
fn combat_damage_to_a_battle_fires_or_battle_and_agnostic_triggers() {
    let mut g = two_player_game();
    let (battle, atk) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_zendikar, 9);
    let stick = g.add_card_to_battlefield(0, catalog::beamtown_beatstick());
    g.battlefield_find_mut(stick).unwrap().attached_to = Some(atk);
    let drinker = g.add_card_to_battlefield(0, catalog::drinker_of_sorrow());
    g.clear_sickness(drinker);
    let before = g.battlefield.iter().filter(|c| c.controller == 0).count();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: atk, target: AttackTarget::Battle(battle) },
        Attack { attacker: drinker, target: AttackTarget::Battle(battle) },
    ]))
    .expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    let treasures = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count();
    assert_eq!(treasures, 1, "the Beatstick's 'player or battle' trigger");
    let after = g.battlefield.iter().filter(|c| c.controller == 0).count();
    assert_eq!(after, before, "one Treasure in, one permanent sacrificed to Drinker of Sorrow");
    assert_eq!(g.battlefield_find(battle).unwrap().counter_count(CounterType::Defense), 1, "8 of 9 defense removed");
}

/// CR 310.6 — a plain "deals combat damage to a player" trigger doesn't hear
/// a hit on a battle (Illvoi Infiltrator has no `or_battle`).
#[test]
fn a_player_only_combat_trigger_ignores_a_battle() {
    let mut g = two_player_game();
    let (battle, _) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_zendikar, 9);
    let sab = g.add_card_to_battlefield(0, catalog::illvoi_infiltrator());
    g.clear_sickness(sab);
    let hand = g.players[0].hand.len();
    g.add_card_to_library(0, catalog::forest());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: sab, target: AttackTarget::Battle(battle) }]))
        .expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].hand.len(), hand, "no draw off a battle hit");
}

/// Bug fix (2026-12-02): Bilbo, Unexpected Adventurer prints "to a player or
/// battle" (CR 310.6) but listened for players only.
#[test]
fn bilbo_reanimates_off_a_battle_hit() {
    let mut g = two_player_game();
    let (battle, _) = seeded_battle_and_attacker(&mut g, catalog::invasion_of_zendikar, 9);
    let bilbo = g.add_card_to_battlefield(0, catalog::bilbo_unexpected_adventurer());
    g.clear_sickness(bilbo);
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bilbo, target: AttackTarget::Battle(battle) }]))
        .expect("attack your own Siege");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert!(g.battlefield_find(bears).is_some(), "the Bears came back off the battle hit");
}
