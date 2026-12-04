//! The Secret Lair Dune commanders and their decks' closers (`decks::cmdr_dune`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn activate(g: &mut GameState, card_id: CardId, target: Option<Target>) -> Result<(), String> {
    g.perform_action(GameAction::ActivateAbility { card_id, ability_index: 0, target, additional_targets: vec![], x_value: None, mode: None })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn cast(g: &mut GameState, card_id: CardId, target: Option<Target>) {
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
}

fn counters(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.counter_count(CounterType::PlusOnePlusOne))
}

/// Irulan's tap: both players draw two, so each crosses "second card this
/// turn" — the controller gains 2, the opponent loses 2. A third seat that
/// draws nothing is untouched.
#[test]
fn irulan_taxes_the_opponents_second_draw_and_rewards_yours() {
    let mut g = pod(3);
    let irulan = g.add_card_to_battlefield(0, catalog::princess_irulan_corrino());
    g.clear_sickness(irulan);
    let (h0, h1) = (g.players[0].hand.len(), g.players[1].hand.len());
    let life = g.players[0].life;
    activate(&mut g, irulan, Some(Target::Player(1))).expect("tap");
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (h0 + 2, h1 + 2));
    assert_eq!((g.players[0].life, g.players[1].life, g.players[2].life), (life + 2, life - 2, life));
}

/// Paul's tap is gated on its power (CR 602.5b); at 4 it puts a counter on
/// each *other* creature you control only.
#[test]
fn paul_pumps_the_team_only_at_four_power() {
    let mut g = pod(2);
    let paul = g.add_card_to_battlefield(0, catalog::paul_atreides_ducal_heir());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(paul);
    assert!(activate(&mut g, paul, None).is_err(), "power 1: can't activate");
    g.battlefield_find_mut(paul).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    activate(&mut g, paul, None).expect("power 4");
    assert_eq!((counters(&g, paul), counters(&g, bear), counters(&g, theirs)), (3, 1, 0));
}

/// CR 702.108b — two prowess instances trigger separately: one noncreature
/// spell is +2/+2. Attacking, Jessica taps and goads one lesser-power creature
/// per opponent; a creature at her power is not a legal target.
#[test]
fn jessica_double_prowess_and_goads_a_smaller_creature_per_opponent() {
    let mut g = pod(3);
    let jess = g.add_card_to_battlefield(0, catalog::reverend_mother_jessica());
    let opt = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, opt, None);
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(jess).unwrap().power, 4, "2 + two prowess triggers");

    let mut g = pod(3);
    let jess = g.add_card_to_battlefield(0, catalog::reverend_mother_jessica());
    g.clear_sickness(jess);
    let elf = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let elf2 = g.add_card_to_battlefield(2, catalog::llanowar_elves());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: jess, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    let goaded = |id| g.battlefield_find(id).is_some_and(|c| c.tapped && g.is_goaded(c));
    assert!(goaded(elf) && goaded(elf2), "one per opponent");
    assert!(!goaded(bear), "power 2 is not lesser than Jessica's 2");
}

/// Shaddam: entering makes you the monarch; another nontoken creature dying
/// while you are offers a Treasure for 1 life; your end step destroys the
/// greatest-power creature among *all* opponents' (not each opponent's).
#[test]
fn shaddam_crowns_mints_and_kills_the_biggest_opposing_creature() {
    let mut g = pod(3);
    let shaddam = g.add_card_to_hand(0, catalog::padishah_emperor_shaddam_iv());
    let life = g.players[0].life;
    g.players[0].mana_pool.add(Color::Black, 7);
    cast(&mut g, shaddam, None);
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(0));
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let big = g.add_card_to_battlefield(2, catalog::craw_wurm());
    let mid = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Permanent(bear)));
    drain_stack(&mut g);
    let treasures = g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token).count();
    assert_eq!((treasures, g.players[0].life), (1, life - 1), "paid 1 life for a Treasure");
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(big).is_none(), "Craw Wurm (6) is the greatest");
    assert!(g.battlefield_find(mid).is_some(), "Hill Giant is seat 1's greatest but not the table's");
}

/// Chani: two land plays a turn; landfall counters a creature (Chani is the
/// only one), and only a Desert adds vigilance, hexproof and haste.
#[test]
fn chani_plays_two_lands_and_a_desert_grants_haste() {
    let mut g = pod(2);
    let chani = g.add_card_to_battlefield(0, catalog::chani_blade_of_sietch_tabr());
    let forest = g.add_card_to_hand(0, catalog::forest());
    let desert = g.add_card_to_hand(0, catalog::desert());
    let kw = |g: &GameState, k| g.computed_permanent(chani).unwrap().keywords().contains(&k);
    g.perform_action(GameAction::PlayLand(forest)).expect("first land");
    drain_stack(&mut g);
    assert_eq!(counters(&g, chani), 1);
    assert!(!kw(&g, Keyword::Haste), "a Forest grants nothing");
    g.perform_action(GameAction::PlayLand(desert)).expect("second land: Chani's extra play");
    drain_stack(&mut g);
    assert_eq!(counters(&g, chani), 2);
    for k in [Keyword::Vigilance, Keyword::Hexproof, Keyword::Haste] {
        assert!(kw(&g, k.clone()), "{k:?} from the Desert");
    }
}

/// Shai-Hulud: every artifact and enchantment is destroyed, and one land is
/// fetched per player who lost one — two here (seats 1 and 2), not three
/// permanents' worth.
#[test]
fn shai_hulud_fetches_a_land_per_player_who_lost_a_permanent() {
    let mut g = pod(3);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let ring2 = g.add_card_to_battlefield(1, catalog::sol_ring());
    let ench = g.add_card_to_battlefield(2, catalog::exploration());
    let wurm = g.add_card_to_hand(0, catalog::shai_hulud());
    g.players[0].mana_pool.add(Color::Green, 9);
    cast(&mut g, wurm, None);
    drain_stack(&mut g);
    assert!([ring, ring2, ench].iter().all(|id| g.battlefield_find(*id).is_none()));
    let lands: Vec<_> = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).collect();
    assert_eq!(lands.len(), 2, "one basic per player who lost a permanent");
    assert!(lands.iter().all(|c| c.tapped));
}

/// Mohiam's tap mills the looked-at card; its end step, paid, exiles both
/// targets' top cards — a nonland one costs its owner its mana value and is
/// plotted (CR 702.170), a land is just exiled.
#[test]
fn mohiam_mills_then_plots_the_top_cards_and_drains_their_owners() {
    let mut g = pod(2);
    let mohiam = g.add_card_to_battlefield(0, catalog::mohiam_imperial_truthsayer());
    g.clear_sickness(mohiam);
    let top = g.players[1].library[0].id;
    activate(&mut g, mohiam, Some(Target::Player(1))).expect("tap");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == top), "milled");

    let bear = g.add_card_to_library(1, catalog::grizzly_bears());
    let n = g.players[1].library.len();
    g.players[1].library.swap(0, n - 1);
    assert_eq!(g.players[1].library[0].id, bear);
    let island = g.players[0].library[0].id;
    let life = g.players[0].life;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear) && g.plotted_cards.contains(&bear), "the Bear is plotted");
    assert!(g.exile.iter().any(|c| c.id == island) && !g.plotted_cards.contains(&island), "a land isn't");
    assert_eq!((g.players[0].life, g.players[1].life), (life, life - 2));
}

/// Nix (rulings): it targets any spell and counters only one no mana was
/// spent to cast — a {0} Memnite, not a paid Grizzly Bears.
#[test]
fn nix_counters_only_a_spell_cast_without_mana() {
    for (free, paid) in [(true, false), (false, true)] {
        let mut g = pod(2);
        let spell = if free { g.add_card_to_hand(0, catalog::memnite()) } else { g.add_card_to_hand(0, catalog::grizzly_bears()) };
        if paid {
            g.players[0].mana_pool.add(Color::Green, 2);
        }
        cast(&mut g, spell, None);
        let nix = g.add_card_to_hand(0, catalog::nix());
        g.players[0].mana_pool.add(Color::Blue, 1);
        cast(&mut g, nix, Some(Target::Permanent(spell)));
        drain_stack(&mut g);
        let countered = g.players[0].graveyard.iter().any(|c| c.id == spell);
        assert_eq!(countered, free, "free {free}");
        assert_eq!(g.battlefield_find(spell).is_some(), paid);
    }
}

/// Baron Vladimir Harkonnen: {T}, sacrifice another legendary creature —
/// target opponent sacrifices a nontoken creature (their pick) and loses 3;
/// their nontoken sacrifice draws the Baron's controller a card.
#[test]
fn baron_harkonnen_edicts_drains_and_draws() {
    let mut g = pod(3);
    let baron = g.add_card_to_battlefield(0, catalog::baron_vladimir_harkonnen());
    g.clear_sickness(baron);
    let fodder = g.add_card_to_battlefield(0, catalog::paul_atreides_ducal_heir());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let (life, hand) = (g.players[1].life, g.players[0].hand.len());
    activate(&mut g, baron, Some(Target::Player(1))).expect("activate");
    assert!(g.battlefield_find(fodder).is_none(), "the legendary cost was paid");
    assert!(g.battlefield_find(theirs).is_none(), "the opponent sacrificed their creature");
    assert_eq!(g.players[1].life, life - 3);
    assert_eq!(g.players[0].hand.len(), hand + 1, "their nontoken sacrifice drew a card");
}

/// The Baron's cost needs *another* legendary creature: alone, it can't
/// activate.
#[test]
fn baron_harkonnen_needs_another_legend() {
    let mut g = pod(2);
    let baron = g.add_card_to_battlefield(0, catalog::baron_vladimir_harkonnen());
    g.clear_sickness(baron);
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(activate(&mut g, baron, Some(Target::Player(1))).is_err());
}

/// Muad'Dib: delirium (four card types in the graveyard) lets you play the
/// top card of your library; without it, you can't.
#[test]
fn muaddib_plays_the_top_card_with_delirium() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::muaddib_prophet_foretold());
    let top = g.players[0].library[0].id; // an Island
    let play = |g: &mut GameState| g.perform_action(GameAction::PlayLand(top));
    assert!(play(&mut g).is_err(), "no delirium");
    for def in [catalog::grizzly_bears(), catalog::lightning_bolt(), catalog::forest(), catalog::sol_ring()] {
        g.add_card_to_graveyard(0, def);
    }
    play(&mut g).expect("delirium: the top card is playable");
    assert!(g.battlefield_find(top).is_some());
}
