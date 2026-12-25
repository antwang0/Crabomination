//! The two-hundred-twenty-sixth run, twelfth part: rules-bending enchantments,
//! life totals that stop mattering, and stolen spells.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn respond(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = g.add_card_to_hand(p, def);
    fund(g, p);
    g.priority.player_with_priority = p;
    g.perform_action(cast_plain(id, target)).expect("in response");
    id
}

fn arrive(g: &mut GameState, id: CardId) {
    while !on_board(g, id) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn exiled(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

fn until(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..300 {
        if g.active_player_idx == seat && g.step == step {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never got to seat {seat}'s {step:?}");
}

/// CR 104.3b / 119.3 — Lich: life goes to nothing and its controller lives;
/// life gained is cards, and its leaving loses the game.
#[test]
fn cr_104_3b_lich() {
    let mut g = game(2);
    let lich = play(&mut g, 0, catalog::lich(), None);
    assert!(g.players[0].life == 0 && g.game_over.is_none());
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::healing_salve(), Some(Target::Player(0)));
    assert_eq!((g.players[0].life, g.players[0].hand.len()), (0, hand + 3));
    play(&mut g, 1, catalog::naturalize(), perm(lich));
    assert_eq!(g.game_over, Some(Some(1)));
}

/// CR 701.21a — Lich's damage trigger takes that many nontoken permanents, and
/// a player who can't loses.
#[test]
fn cr_701_21a_lich_pays_damage_in_permanents() {
    let mut g = game(2);
    play(&mut g, 0, catalog::lich(), None);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let mine = |g: &GameState| g.battlefield.iter().filter(|c| c.controller == 0).count();
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert_eq!((mine(&g), g.game_over), (1, None));
    let theirs = body("Big", 5, 5, vec![]);
    let _ = theirs;
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert_eq!(g.game_over, Some(Some(1)));
}

/// CR 614.6 — Transcendence turns a loss into twice the gain, and twenty is
/// lethal.
#[test]
fn cr_104_3_transcendence_loses_at_twenty() {
    let mut g = game(2);
    g.players[0].life = 5;
    g.add_card_to_battlefield(0, catalog::transcendence());
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert_eq!((g.players[0].life, g.game_over), (8, None));
    for _ in 0..4 {
        play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    }
    assert_eq!(g.game_over, Some(Some(1)), "at 20 life");
}

/// CR 614.11 / 121.6 — Chains of Mephistopheles on a draw outside the draw
/// step: discard then draw with a hand, mill with none.
#[test]
fn cr_614_11_chains_of_mephistopheles() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::chains_of_mephistopheles());
    let junk = g.add_card_to_hand(1, catalog::grizzly_bears());
    let spare = g.add_card_to_hand(1, catalog::grizzly_bears());
    let lib = g.players[1].library.len();
    play(&mut g, 1, catalog::divination(), None);
    let gone = [junk, spare].iter().filter(|id| g.players[1].graveyard.iter().any(|c| c.id == **id)).count();
    assert!(gone >= 1);
    assert_eq!((g.players[1].hand.len(), lib - g.players[1].library.len()), (2, 2));
    g.players[1].hand.clear();
    let (lib, gy) = (g.players[1].library.len(), g.players[1].graveyard.len());
    play(&mut g, 1, catalog::divination(), None);
    assert_eq!(g.players[1].hand.len(), 0);
    assert_eq!((lib - g.players[1].library.len(), g.players[1].graveyard.len() - gy), (2, 3));
}

/// CR 121.2 / 101.2 — Omen Machine: no draws, and the draw step's trigger puts
/// a land onto the battlefield.
#[test]
fn cr_101_2_omen_machine() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::omen_machine());
    let hand = g.players[1].hand.len();
    play(&mut g, 1, catalog::divination(), None);
    assert_eq!(g.players[1].hand.len(), hand);
    let land = g.add_card_to_library(0, catalog::forest());
    let i = g.players[0].library.iter().position(|c| c.id == land).unwrap();
    let c = g.players[0].library.remove(i);
    g.players[0].library.insert(0, c);
    until(&mut g, 0, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, land));
}

/// CR 701.6 / 107.3 — Dovescape's Birds count the countered spell's mana value,
/// X included; a creature spell passes.
#[test]
fn cr_202_3e_dovescape_counts_x() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::dovescape());
    let blaze = g.add_card_to_hand(1, catalog::blaze());
    g.active_player_idx = 1;
    fund(&mut g, 1);
    g.priority.player_with_priority = 1;
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: blaze, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: Some(4),
    })
    .expect("X = 4");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.controller == 1).count(), 5);
    let bear = play(&mut g, 1, catalog::grizzly_bears(), None);
    assert!(on_board(&g, bear));
}

/// CR 607.2a — Tidehollow Sculler destroyed with its enters trigger waiting:
/// the leave trigger returns nothing, and the card stays exiled.
#[test]
fn cr_607_2a_tidehollow_sculler_trick() {
    let mut g = game(2);
    let prize = g.add_card_to_hand(1, catalog::serra_angel());
    script(&mut g, vec![DecisionAnswer::Cards(vec![prize])]);
    let sculler = put_on_stack(&mut g, 0, catalog::tidehollow_sculler(), None);
    arrive(&mut g, sculler);
    respond(&mut g, 0, catalog::murder(), perm(sculler));
    drain_stack(&mut g);
    assert!(exiled(&g, prize));
}

/// CR 603.6e — Kitesail Freebooter says "until": gone first, it exiles nothing.
#[test]
fn cr_610_3a_kitesail_freebooter_gone_first() {
    let mut g = game(2);
    let prize = g.add_card_to_hand(1, catalog::lightning_helix());
    let pirate = put_on_stack(&mut g, 0, catalog::kitesail_freebooter(), None);
    arrive(&mut g, pirate);
    respond(&mut g, 0, catalog::murder(), perm(pirate));
    drain_stack(&mut g);
    assert!(!exiled(&g, prize) && g.players[1].hand.iter().any(|c| c.id == prize));
}

/// CR 607.2a — Spell Queller dies and the spell's owner casts it free.
#[test]
fn cr_607_2a_spell_queller_gives_it_back() {
    let mut g = game(2);
    let bear = put_on_stack(&mut g, 1, catalog::grizzly_bears(), None);
    let queller = respond(&mut g, 0, catalog::spell_queller(), None);
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    play(&mut g, 1, catalog::murder(), perm(queller));
    assert!(on_board(&g, bear));
}

/// CR 608.3 / 112.2 — a planeswalker spell Commandeer took enters under its new
/// controller, with its loyalty.
#[test]
fn cr_608_3_commandeer_takes_a_planeswalker() {
    let mut g = game(2);
    let lili = put_on_stack(&mut g, 1, catalog::liliana_of_the_veil(), None);
    respond(&mut g, 0, catalog::commandeer(), perm(lili));
    drain_stack(&mut g);
    let c = g.battlefield_find(lili).expect("resolved");
    assert_eq!((c.controller, c.owner, c.counter_count(CounterType::Loyalty)), (0, 1, 3));
}

/// CR 701.6a — Desertion takes a creature it counters; an uncounterable one
/// just resolves.
#[test]
fn cr_701_6a_desertion_steals() {
    let mut g = game(2);
    let angel = put_on_stack(&mut g, 1, catalog::serra_angel(), None);
    respond(&mut g, 0, catalog::desertion(), perm(angel));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    let smiter = put_on_stack(&mut g, 1, catalog::loxodon_smiter(), None);
    respond(&mut g, 0, catalog::desertion(), perm(smiter));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(smiter).unwrap().controller, 1);
}

/// CR 119.7 — Soul Conduit between two players: one gains, the other loses.
#[test]
fn cr_119_7_soul_conduit() {
    let mut g = game(3);
    let conduit = g.add_card_to_battlefield(0, catalog::soul_conduit());
    g.players[1].life = 3;
    g.players[2].life = 30;
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: conduit,
        ability_index: 0,
        target: Some(Target::Player(1)),
        additional_targets: vec![Target::Player(2)],
        x_value: None,
        mode: None,
    })
    .expect("exchange");
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[2].life), (30, 3));
}

/// CR 607.2a / 400.7 — Worldgorger Dragon eats its controller's board and gives
/// it back untapped and new.
#[test]
fn cr_607_2a_worldgorger_dragon() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    let theirs = g.add_card_to_battlefield(1, catalog::forest());
    g.battlefield_find_mut(forest).unwrap().tapped = true;
    let dragon = play(&mut g, 0, catalog::worldgorger_dragon(), None);
    assert!(exiled(&g, forest) && on_board(&g, theirs) && on_board(&g, dragon));
    play(&mut g, 1, catalog::murder(), perm(dragon));
    assert!(!g.battlefield_find(forest).expect("back").tapped);
}

/// CR 614.12 / 701.12b — Form of the Dragon: five life at each end step, and
/// creatures without flying stay home.
#[test]
fn cr_119_5_form_of_the_dragon() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::form_of_the_dragon());
    let walker = g.add_card_to_battlefield(1, body("Walker", 2, 2, vec![]));
    let flyer = g.add_card_to_battlefield(1, body("Flyer", 1, 1, vec![Keyword::Flying]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.players[0].life, 5);
    for id in [walker, flyer] {
        g.clear_sickness(id);
    }
    until(&mut g, 1, TurnStep::DeclareAttackers);
    let swing = |a| GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(0) }]);
    assert!(g.perform_action(swing(walker)).is_err());
    g.perform_action(swing(flyer)).expect("it flies");
}

/// CR 106.4 / 701.10 — Doubling Cube doubles each kind of unspent mana.
#[test]
fn cr_701_10f_doubling_cube() {
    use crabomination::mana::Color;
    let mut g = game(2);
    let cube = g.add_card_to_battlefield(0, catalog::doubling_cube());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: cube, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("{3}, {T}");
    assert_eq!(g.players[0].mana_pool.total(), 8);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 4);
}

/// CR 101.2 / 601.3 — Ethersworn Canonist allows one nonartifact spell a turn
/// and any number of artifacts, for each player.
#[test]
fn cr_101_2_ethersworn_canonist() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::ethersworn_canonist());
    play(&mut g, 0, catalog::bonesplitter(), None);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    play(&mut g, 0, catalog::bonesplitter(), None);
    let more = g.add_card_to_hand(0, catalog::lightning_bolt());
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(cast_plain(more, Some(Target::Player(1)))).is_err());
}

/// CR 400.7 / 613.7 — Cloudshift on a creature its caster stole: it comes back
/// under the caster's control, for good.
#[test]
fn cr_400_7_cloudshift_keeps_a_stolen_creature() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let magic = play(&mut g, 0, catalog::control_magic(), perm(angel));
    play(&mut g, 0, catalog::cloudshift(), perm(angel));
    assert!(!on_board(&g, magic), "its host left");
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
}

/// CR 608.2f — Balance counts what's there as each part comes round: lands,
/// then cards in hand, then creatures.
#[test]
fn cr_608_2c_balance() {
    let mut g = game(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::forest());
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.add_card_to_hand(1, catalog::forest());
    }
    g.add_card_to_battlefield(0, catalog::plains());
    g.players[0].hand.clear();
    play(&mut g, 0, catalog::balance(), None);
    let n = |g: &GameState, t| g.battlefield.iter().filter(|c| c.controller == 1 && c.definition.card_types.contains(&t)).count();
    assert_eq!((n(&g, CardType::Land), n(&g, CardType::Creature), g.players[1].hand.len()), (1, 0, 0));
}

/// CR 603.4 — Oath of Druids asks as the upkeep begins and again as it
/// resolves: the creature gone in response, nothing is dug.
#[test]
fn cr_603_4_oath_of_druids() {
    for answered in [false, true] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::oath_of_druids());
        let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let angel = g.add_card_to_library(0, catalog::serra_angel());
        script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
        until(&mut g, 1, TurnStep::End);
        until(&mut g, 0, TurnStep::Upkeep);
        if answered {
            respond(&mut g, 0, catalog::murder(), perm(theirs));
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, angel), !answered);
    }
}

/// CR 707.10 — Echo Mage at level 4 copies twice, each with its own target.
#[test]
fn cr_707_10_echo_mage_copies_twice() {
    let mut g = game(2);
    let mage = g.add_card_to_battlefield(0, catalog::echo_mage());
    g.clear_sickness(mage);
    g.battlefield_find_mut(mage).unwrap().counters.insert(CounterType::Level, 4);
    assert_eq!(pt(&g, mage), (2, 5));
    let life = g.players[1].life;
    let bolt = put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    g.priority.player_with_priority = 0;
    let n = g.battlefield_find(mage).unwrap().definition.activated_abilities.len();
    let copied = (0..n + 2).any(|i| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: mage, ability_index: i, target: perm(bolt), additional_targets: vec![], x_value: None, mode: None,
        })
        .is_ok()
    });
    assert!(copied);
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 9);
}
