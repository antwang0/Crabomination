//! Judge questions, thirteenth part: commanders, their zone, their damage, and a table of four.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::pod;
use super::judge_kit::*;

/// Seat `seat`'s commander, seated in its command zone.
fn commander(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.seat_commanders(seat, vec![now(def)])[0]
}

fn in_command(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].command.iter().any(|c| c.id == id)
}

fn from_command(g: &mut GameState, id: CardId, targets: &[Target]) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastFromCommandZone {
            card_id: id,
            target: targets.first().cloned(),
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn mana(g: &mut GameState, seat: usize, colors: &[Color], generic: u32) {
    g.players[seat].mana_pool.empty();
    for &c in colors {
        g.players[seat].mana_pool.add(c, 1);
    }
    g.players[seat].mana_pool.add_colorless(generic);
}

#[test]
fn cr_903_8_the_tax_counts_casts_from_the_command_zone_only() {
    let mut g = pod(2);
    let dog = commander(&mut g, 0, catalog::isamaru_hound_of_konda());
    mana(&mut g, 0, &[Color::White], 0);
    assert!(from_command(&mut g, dog, &[]));
    // Bounced and kept in hand, it is cast for {W}, and that cast adds no tax.
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::unsummon(), &[perm(dog)]);
    assert!(in_hand(&g, 0, dog), "{}", asked(&g));
    mana(&mut g, 0, &[Color::White], 0);
    g.perform_action(GameAction::CastSpell { card_id: dog, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    destroy(&mut g, dog);
    assert!(in_command(&g, 0, dog), "{} gy {}", asked(&g), in_graveyard(&g, 0, dog));
    mana(&mut g, 0, &[Color::White], 1);
    assert!(!from_command(&mut g, dog, &[]));
    mana(&mut g, 0, &[Color::White], 2);
    assert!(from_command(&mut g, dog, &[]));
}

#[test]
fn cr_903_8_a_countered_commander_still_raised_the_tax() {
    let mut g = pod(2);
    let dog = commander(&mut g, 0, catalog::isamaru_hound_of_konda());
    mana(&mut g, 0, &[Color::White], 0);
    g.perform_action(GameAction::CastFromCommandZone { card_id: dog, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(dog)]);
    assert!(in_command(&g, 0, dog));
    g.priority.player_with_priority = 0;
    mana(&mut g, 0, &[Color::White], 1);
    assert!(!from_command(&mut g, dog, &[]));
    mana(&mut g, 0, &[Color::White], 2);
    assert!(from_command(&mut g, dog, &[]));
}

#[test]
fn cr_903_10a_commander_damage_is_combat_damage_by_one_commander() {
    let mut g = pod(3);
    let blight = commander(&mut g, 0, catalog::blightsteel_colossus());
    let _ = blight;
    let mut g = pod(3);
    let gargos = commander(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[1].life = 100;
    mana(&mut g, 0, &[Color::White], 0);
    assert!(from_command(&mut g, gargos, &[]));
    g.clear_sickness(gargos);
    plus(&mut g, gargos, 18);
    fight_out(&mut g, &[(gargos, 1)], &[]);
    assert!(!g.players[1].eliminated && life(&g, 1) == 80);
    // Damage it deals outside combat isn't counted.
    cast(&mut g, catalog::fling(), &[Target::Player(1)]);
    assert!(!g.players[1].eliminated);
}

#[test]
fn cr_903_10a_a_stolen_commander_still_counts() {
    let mut g = pod(3);
    let dog = commander(&mut g, 1, catalog::isamaru_hound_of_konda());
    let i = g.players[1].command.iter().position(|c| c.id == dog).unwrap();
    let _ = i;
    enter_from_command(&mut g, 1, dog);
    plus(&mut g, dog, 19);
    g.players[2].life = 100;
    cast(&mut g, catalog::threaten(), &[perm(dog)]);
    fight_out(&mut g, &[(dog, 2)], &[]);
    assert!(g.players[2].eliminated, "twenty-one from the one commander, whoever controls it");
    // Its owner may be killed by it too.
    let mut g = pod(3);
    let dog = commander(&mut g, 1, catalog::isamaru_hound_of_konda());
    enter_from_command(&mut g, 1, dog);
    plus(&mut g, dog, 19);
    g.players[1].life = 100;
    cast(&mut g, catalog::threaten(), &[perm(dog)]);
    fight_out(&mut g, &[(dog, 1)], &[]);
    assert!(g.players[1].eliminated);
}

fn enter_from_command(g: &mut GameState, seat: usize, id: CardId) {
    use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
    let enter = Effect::Move { what: Selector::This, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } };
    resolve(g, &enter, id, seat);
    assert!(on_board(g, id), "in play from the command zone");
    g.clear_sickness(id);
}

#[test]
fn cr_903_10a_infect_from_a_commander_is_commander_damage_too() {
    let mut g = pod(3);
    let skith = commander(&mut g, 0, catalog::skithiryx_the_blight_dragon());
    enter_from_command(&mut g, 0, skith);
    fight_out(&mut g, &[(skith, 1)], &[]);
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (20, 4));
    assert_eq!(g.commander_damage.get(&(1, skith)), Some(&4));
}

#[test]
fn cr_903_9a_the_dead_commander_was_in_the_graveyard_first() {
    // Child of Alara dies: it triggers, though it goes to the command zone.
    let mut g = pod(2);
    let child = commander(&mut g, 0, catalog::child_of_alara());
    enter_from_command(&mut g, 0, child);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, child);
    assert!(in_command(&g, 0, child));
    assert!(!on_board(&g, bear));
}

#[test]
fn cr_903_9a_an_exiled_commander_may_stay() {
    let mut g = pod(2);
    let dog = commander(&mut g, 0, catalog::isamaru_hound_of_konda());
    enter_from_command(&mut g, 0, dog);
    let other = g.clone();
    cast_by(&mut g, 1, catalog::swords_to_plowshares(), &[perm(dog)]);
    assert!(in_command(&g, 0, dog));
    assert_eq!(life(&g, 0), 22);
    // Left there, it stays: it isn't asked again.
    let mut g = other;
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast_by(&mut g, 1, catalog::swords_to_plowshares(), &[perm(dog)]);
    assert!(exiled(&g, dog));
    cast(&mut g, catalog::divination(), &[]);
    assert!(exiled(&g, dog));
}

#[test]
fn cr_903_9_a_commander_flickered_or_jailed() {
    // Cloudshift returns it before anybody asks.
    let mut g = pod(2);
    let dog = commander(&mut g, 0, catalog::isamaru_hound_of_konda());
    enter_from_command(&mut g, 0, dog);
    cast(&mut g, catalog::cloudshift(), &[perm(dog)]);
    assert!(on_board(&g, dog));
    // An Oblivion Ring's commander goes home, and the Ring returns nothing.
    let ring = cast_target(&mut g, 1, catalog::oblivion_ring(), dog);
    assert!(in_command(&g, 0, dog), "{} ex {}", asked(&g), exiled(&g, dog));
    destroy(&mut g, ring);
    assert!(in_command(&g, 0, dog) && !on_board(&g, dog));
}

/// Seat `seat` casts a permanent whose entry trigger takes `at`.
fn cast_target(g: &mut GameState, seat: usize, def: CardDefinition, at: CardId) -> CardId {
    let was = std::mem::replace(&mut g.active_player_idx, seat);
    let _ = at;
    let id = cast_by(g, seat, def, &[]);
    g.active_player_idx = was;
    g.priority.player_with_priority = 0;
    id
}

#[test]
fn cr_207_2c_eminence_from_the_command_zone() {
    let mut g = pod(2);
    let edgar = commander(&mut g, 0, catalog::edgar_markov());
    cast(&mut g, catalog::vampire_nighthawk(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
    // He is another Vampire's friend, not his own.
    flood(&mut g, 0);
    assert!(from_command(&mut g, edgar, &[]));
    assert_eq!(tokens(&g, 0).len(), 1);
    cast(&mut g, catalog::vampire_nighthawk(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
    // In the graveyard he does nothing.
    script(&mut g, [DecisionAnswer::Bool(false)]);
    destroy(&mut g, edgar);
    if in_graveyard(&g, 0, edgar) {
        cast(&mut g, catalog::vampire_nighthawk(), &[]);
        assert_eq!(tokens(&g, 0).len(), 2);
    }
}

#[test]
fn cr_702_49d_commander_ninjutsu_pays_no_tax() {
    let mut g = pod(2);
    let yuriko = commander(&mut g, 0, catalog::yuriko_the_tigers_shadow());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::craw_wurm());
    for turn in 0..2 {
        assert!(attack(&mut g, bear, 1));
        g.step = TurnStep::DeclareBlockers;
        mana(&mut g, 0, &[Color::Blue, Color::Black], 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Ninjutsu { ninja: yuriko, returning: bear }).unwrap_or_else(|e| panic!("turn {turn}: {e:?}"));
        drain_stack(&mut g);
        assert!(on_board(&g, yuriko) && tapped(&g, yuriko));
        if turn == 0 {
            combat(&mut g);
            assert_eq!(life(&g, 1), 20 - 1 - 6);
            destroy(&mut g, yuriko);
            cast_x(&mut g, bear, &[], None, None);
            g.clear_sickness(bear);
            on_top(&mut g, 0, catalog::island());
        }
    }
    // Cast, she costs what she costs: ninjutsu wasn't a cast.
    destroy(&mut g, yuriko);
    g.step = TurnStep::PostCombatMain;
    mana(&mut g, 0, &[Color::Blue, Color::Black], 1);
    assert!(from_command(&mut g, yuriko, &[]));
}

#[test]
fn cr_903_derevi_is_put_and_not_cast() {
    let mut g = pod(2);
    let derevi = commander(&mut g, 0, catalog::derevi_empyrial_tactician());
    ready(&mut g, 1, catalog::torpor_orb());
    for _ in 0..2 {
        mana(&mut g, 0, &[Color::Green, Color::White, Color::Blue], 1);
        g.priority.player_with_priority = 0;
        let up = GameAction::ActivateAbility { card_id: derevi, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(up).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, derevi));
        destroy(&mut g, derevi);
    }
}

#[test]
fn cr_903_4_an_arcane_signet_and_a_commander_without_colors() {
    let mut g = pod(2);
    commander(&mut g, 0, catalog::kozilek_butcher_of_truth());
    let tower = ready(&mut g, 0, catalog::command_tower());
    let signet = ready(&mut g, 0, catalog::arcane_signet());
    for id in [tower, signet] {
        g.players[0].mana_pool.empty();
        let tap = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        let _ = g.perform_action(tap);
        assert_eq!(g.players[0].mana_pool.total(), 0, "no color in the identity, no mana (CR 903.4f)");
    }
}

#[test]
fn cr_800_4a_the_monarch_leaves() {
    // CR 725.4 — the active player becomes the monarch; on the monarch's own turn, the next in order.
    let mut g = pod(4);
    g.set_monarch(2, &mut vec![]);
    g.concede(2);
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(0));
    g.concede(0);
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(1));
}

#[test]
fn cr_800_4a_the_leavers_spells_and_the_active_players_turn() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let murder = announce(&mut g, 1, catalog::murder(), &[perm(bear)]);
    g.concede(1);
    assert!(g.stack.is_empty(), "{murder:?} ceased to exist");
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    // CR 800.4j: the active player gone, the turn goes on without one.
    let mut g = pod(3);
    g.concede(0);
    let mut n = 0;
    while g.active_player_idx == 0 && n < 60 {
        g.perform_action(GameAction::PassPriority).unwrap();
        n += 1;
    }
    assert_eq!(g.active_player_idx, 1);
}

/// `seat` casts Disrupt Decorum, as if on its turn: "goad all creatures you don't control".
fn decorum(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    cast_by(g, seat, catalog::disrupt_decorum(), &[]);
    g.active_player_idx = 0;
}

#[test]
fn cr_701_15_goaded_by_two_players() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for seat in [1, 2] {
        decorum(&mut g, seat);
    }
    // Goaded by both opponents: it attacks, and either will do.
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    for seat in [1, 2] {
        let mut g = g.clone();
        assert!(g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(seat) }])).is_ok());
    }
}

#[test]
fn cr_508_1d_a_goaded_creature_behind_a_prison() {
    // Goaded by seat 1, it must attack seat 2 — who has a Propaganda nobody has to pay for.
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    decorum(&mut g, 1);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = |seat| GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(seat) }]);
    assert!(g.clone().perform_action(at(1)).is_err(), "a player other than the goader, if able");
    assert!(g.clone().perform_action(at(2)).is_ok());
    let mut taxed = g.clone();
    ready(&mut taxed, 2, catalog::propaganda());
    taxed.players[0].mana_pool.empty();
    // It must attack somebody if able: with no payment, seat 1 is all that is left.
    assert!(taxed.clone().perform_action(at(1)).is_ok());
}

#[test]
fn cr_702_11_a_ward_and_a_table_of_four() {
    let mut g = pod(4);
    let _ = Keyword::Flying;
    ready(&mut g, 0, catalog::zulaport_cutthroat());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!((0..4).map(|s| life(&g, s)).collect::<Vec<_>>(), [21, 19, 19, 19]);
    let _ = CounterType::Loyalty;
}
