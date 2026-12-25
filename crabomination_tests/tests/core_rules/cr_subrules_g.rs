//! The two-hundred-twenty-sixth run, seventh part: tournament-famous rulings.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

/// A Commander game: a duel keeps some older behaviour for its nets.
fn pod(n: usize) -> GameState {
    let mut g = game(n);
    let id = g.add_card_to_library(0, catalog::colossapede());
    g.players[0].commanders.push(id);
    g
}

fn arrive(g: &mut GameState, id: CardId) {
    while g.battlefield_find(id).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn next_turn(g: &mut GameState) {
    let t = g.turn_number;
    while g.turn_number == t {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
}

/// CR 704.3 — state-based actions wait for the spell to finish: a 2/3
/// Tarmogoyf survives the Bolt that puts an instant in a graveyard.
#[test]
fn cr_704_3_tarmogoyf_survives_the_first_bolt() {
    let mut g = pod(2);
    g.add_card_to_graveyard(1, catalog::forest());
    g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let goyf = g.add_card_to_battlefield(1, catalog::tarmogoyf());
    assert_eq!(pt(&g, goyf), (2, 3));
    play(&mut g, 0, catalog::lightning_bolt(), perm(goyf));
    assert_eq!(pt(&g, goyf), (3, 4));
}

/// CR 603.6e / 610.3 — Oblivion Ring gone before its enters trigger resolves:
/// the leave trigger returns nothing, then the exile is for good.
#[test]
fn cr_607_2a_the_oblivion_ring_trick() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ring = put_on_stack(&mut g, 0, catalog::oblivion_ring(), None);
    arrive(&mut g, ring);
    seat(&mut g, 0);
    let nat = g.add_card_to_hand(0, catalog::naturalize());
    cast_at(&mut g, nat, Target::Permanent(ring));
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear));
}

/// CR 702.79a — Melira: no -1/-1 counter can be put on Kitchen Finks, so it
/// persists again and again.
#[test]
fn cr_702_79a_persist_under_melira() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::melira_sylvok_outcast());
    let finks = play(&mut g, 0, catalog::kitchen_finks(), None);
    let life = g.players[0].life;
    for n in 1..=3 {
        play(&mut g, 1, catalog::murder(), perm(finks));
        assert_eq!(pt(&g, finks), (3, 2));
        assert_eq!(g.players[0].life - life, 2 * n);
    }
}

/// CR 115.7a — Spellskite can only become a target it could legally be: a Bolt
/// moves to it, an ability that targets only a player doesn't.
#[test]
fn cr_115_7a_spellskite_takes_only_what_can_target_it() {
    let mut g = game(2);
    let skite = g.add_card_to_battlefield(1, catalog::spellskite());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = put_on_stack(&mut g, 0, catalog::lightning_bolt(), perm(bear));
    seat(&mut g, 1);
    g.perform_action(ability(skite, 0, perm(bolt))).expect("redirect");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some());
    assert_eq!(g.battlefield_find(skite).unwrap().damage, 3);
}

/// CR 614.17 / 603.2 — Phyrexian Dreadnought with Torpor Orb stays.
#[test]
fn cr_603_2_dreadnought_under_torpor_orb() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::torpor_orb());
    let d = play(&mut g, 0, catalog::phyrexian_dreadnought(), None);
    assert_eq!(pt(&g, d), (12, 12));
}

/// CR 725.1 — Sundial of the Infinite ends the turn with Final Fortune's
/// "you lose the game" on the stack: it is exiled and never resolves.
#[test]
fn cr_725_1b_sundial_beats_final_fortune() {
    let mut g = game(2);
    let sun = g.add_card_to_battlefield(0, catalog::sundial_of_the_infinite());
    play(&mut g, 0, catalog::final_fortune(), None);
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 0, "the extra turn");
    while !(g.step == TurnStep::End && !g.stack.is_empty()) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    seat(&mut g, 0);
    g.perform_action(ability(sun, 0, None)).expect("end the turn");
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.game_over.is_none() && !g.players[0].eliminated);
}

/// CR 614.1 — Angel's Grace: damage can't take you below 1, loss of life can,
/// and you don't lose this turn.
#[test]
fn cr_104_3b_angels_grace_floors_damage() {
    let mut g = game(2);
    g.players[0].life = 3;
    play(&mut g, 0, catalog::angels_grace(), None);
    play(&mut g, 1, catalog::flame_rift(), None);
    assert_eq!(g.players[0].life, 1);
    assert!(!g.players[0].eliminated);
}

/// CR 606.4 / 614.16 — Doubling Season doubles a planeswalker's entering
/// loyalty, not the counters a loyalty cost puts on it.
#[test]
fn cr_606_4_doubling_season_leaves_loyalty_costs_alone() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let e = play(&mut g, 0, catalog::elspeth_knight_errant(), None);
    let loyalty = |g: &GameState| g.battlefield_find(e).unwrap().counter_count(CounterType::Loyalty);
    assert_eq!(loyalty(&g), 8);
    seat(&mut g, 0);
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: e, ability_index: 0, target: None, x_value: None }).expect("+1");
    drain_stack(&mut g);
    assert_eq!(loyalty(&g), 9);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 2, "the Soldier is doubled");
}

/// CR 715.2b / 714.3 — a Saga entering with two lore counters at once triggers
/// both chapters (Doubling Season).
#[test]
fn cr_715_2b_two_lore_counters_trigger_both_chapters() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let saga = play(&mut g, 0, catalog::history_of_benalia(), None);
    assert_eq!(g.battlefield_find(saga).map(|c| c.counter_count(CounterType::Lore)), Some(2));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 4, "two Knights, twice each");
}

/// CR 122.1 / 120.3b — Solemnity with Phyrexian Unlife: damage at 0 life gives
/// no poison and no loss.
#[test]
fn cr_120_3b_solemnity_and_phyrexian_unlife() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::solemnity());
    g.add_card_to_battlefield(1, catalog::phyrexian_unlife());
    g.players[1].life = 0;
    for _ in 0..4 {
        play(&mut g, 0, catalog::flame_rift(), None);
    }
    assert_eq!((g.players[1].life, g.players[1].poison_counters), (0, 0));
    assert!(!g.players[1].eliminated);
}

/// CR 614.17 — Dark Depths entering under Solemnity has no ice: Marit Lage.
#[test]
fn cr_614_12_dark_depths_under_solemnity() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::solemnity());
    let depths = g.add_card_to_hand(0, catalog::dark_depths());
    g.perform_action(GameAction::PlayLand(depths)).expect("land");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Marit Lage"));
}

/// CR 107.3b — a spell cast without paying its mana cost has X = 0.
#[test]
fn cr_107_3b_omniscience_makes_x_zero() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::omniscience());
    let ball = g.add_card_to_hand(0, catalog::blaze());
    let life = g.players[1].life;
    g.players[0].mana_pool.empty();
    let r = g.perform_action(GameAction::CastSpell {
        card_id: ball, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(5),
    });
    if r.is_ok() {
        drain_stack(&mut g);
    }
    assert_eq!(g.players[1].life, life, "no free X");
}

/// CR 603.6a / 613.1f — Humility: a creature enters with no enters ability.
#[test]
fn cr_603_6a_humility_stops_enters_abilities() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::humility());
    let life = g.players[0].life;
    let finks = play(&mut g, 0, catalog::kitchen_finks(), None);
    assert_eq!((pt(&g, finks), g.players[0].life), ((1, 1), life));
}

/// CR 614.17 — Grafdigger's Cage: undying can't put the card back.
#[test]
fn cr_614_17_the_cage_holds_undying() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
    let wolf = g.add_card_to_battlefield(0, catalog::young_wolf());
    play(&mut g, 1, catalog::murder(), perm(wolf));
    assert!(g.players[0].graveyard.iter().any(|c| c.id == wolf));
}

/// CR 605.1 — Karn, the Great Creator stops an opponent's artifact's mana ability and its equip;
/// Pithing Needle never stops a mana ability.
#[test]
fn cr_605_1a_karn_and_pithing_needle() {
    let mut g = game(2);
    let mox = g.add_card_to_battlefield(0, catalog::mox_sapphire());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    script(&mut g, vec![DecisionAnswer::NamedCard("Mox Sapphire".into())]);
    play(&mut g, 1, catalog::pithing_needle(), None);
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(ability(mox, 0, None)).expect("a mana ability");
    play(&mut g, 1, catalog::karn_the_great_creator(), None);
    g.battlefield_find_mut(mox).unwrap().tapped = false;
    g.active_player_idx = 0;
    seat(&mut g, 0);
    assert!(g.perform_action(ability(mox, 0, None)).is_err());
    assert!(g.perform_action(GameAction::Equip { equipment: axe, target: bear }).is_err());
}

/// CR 202.3 — Chalice of the Void at 0 counters a suspended Ancestral Vision's
/// cast (no mana cost is mana value 0).
#[test]
fn cr_702_62a_chalice_at_zero_counters_a_suspended_cast() {
    for chalice in [true, false] {
        let mut g = game(2);
        if chalice {
            g.add_card_to_battlefield(1, catalog::chalice_of_the_void());
        }
        let vision = g.add_card_to_hand(0, catalog::ancestral_vision());
        g.perform_action(GameAction::Suspend { card_id: vision }).expect("suspend");
        let exiled = g.exile.iter_mut().find(|c| c.id == vision).unwrap();
        exiled.remove_counters(CounterType::Time, 3);
        let hand = g.players[0].hand.len();
        while !(g.active_player_idx == 0 && g.step == TurnStep::Draw) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let drew = g.players[0].hand.len() as i32 - hand as i32;
        assert_eq!(drew >= 3, !chalice, "drew {drew}");
    }
}

/// CR 601.2f — Omniscience under Trinisphere still pays three.
#[test]
fn cr_601_2f_trinisphere_taxes_a_free_spell() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::omniscience());
    g.add_card_to_battlefield(1, catalog::trinisphere());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    assert!(g.perform_action(cast_plain(bear, None)).is_err());
    // One too few of the right color for the printed cost: only the free cast
    // can take these.
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("three");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 101.2 — Cavern of Souls mana makes the creature spell uncounterable; the
/// counterspell resolves and does nothing.
#[test]
fn cr_101_2_an_uncounterable_spell_can_be_targeted() {
    let mut g = game(2);
    let mut def = body("Troll", 3, 3, vec![Keyword::CantBeCountered]);
    def.cost = crabomination::mana::cost(&[crabomination::mana::g()]);
    let troll = put_on_stack(&mut g, 0, def, None);
    let c = g.add_card_to_hand(1, catalog::counterspell());
    seat(&mut g, 1);
    g.perform_action(cast_plain(c, perm(troll))).expect("a legal target");
    drain_stack(&mut g);
    assert!(g.battlefield_find(troll).is_some());
}

/// CR 613.4a / 604.3 — Master of Waves' Elementals live on its anthem: they die
/// with it.
#[test]
fn cr_704_5f_elementals_die_with_master_of_waves() {
    let mut g = game(2);
    let m = play(&mut g, 0, catalog::master_of_waves(), None);
    let tokens = g.battlefield.iter().filter(|c| c.is_token).count();
    assert_eq!(tokens, 1, "devotion to blue");
    play(&mut g, 1, catalog::murder(), perm(m));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 0);
}

/// CR 707.2 / 302.6 — Kiki-Jiki's copy of Zealous Conscripts untaps Kiki-Jiki.
#[test]
fn cr_603_6a_a_token_copys_enters_ability_triggers() {
    let mut g = game(2);
    let kiki = g.add_card_to_battlefield(0, catalog::kiki_jiki_mirror_breaker());
    let exarch = g.add_card_to_battlefield(0, catalog::zealous_conscripts());
    g.clear_sickness(kiki);
    seat(&mut g, 0);
    g.perform_action(ability(kiki, 0, perm(exarch))).expect("copy");
    while !g.battlefield.iter().any(|c| c.is_token) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1, "its enters ability triggered");
    drain_stack(&mut g);
    next_turn(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.is_token), "sacrificed at the end step");
}

/// CR 104.3c / 603.4 — Thassa's Oracle with an empty library wins as it
/// resolves, blue devotion or not.
#[test]
fn cr_104_2b_thassas_oracle_with_no_library() {
    let mut g = game(2);
    g.players[0].library.clear();
    play(&mut g, 0, catalog::thassas_oracle(), None);
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 603.2d — Panharmonicon doubles its controller's trigger off an
/// artifact or creature, not a trigger of an opponent's.
#[test]
fn cr_603_2d_panharmonicon_is_its_controllers() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::panharmonicon());
    let warden = |g: &mut GameState, p: usize| g.add_card_to_battlefield(p, catalog::soul_warden());
    warden(&mut g, 0);
    warden(&mut g, 1);
    let life = [g.players[0].life, g.players[1].life];
    play(&mut g, 1, catalog::grizzly_bears(), None);
    assert_eq!((g.players[0].life - life[0], g.players[1].life - life[1]), (2, 1));
}

/// CR 601.3 — Grand Abolisher: on its controller's turn opponents cast nothing
/// and activate nothing of an artifact, creature or enchantment — a land taps.
#[test]
fn cr_101_2_grand_abolisher() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::grand_abolisher());
    let bird = g.add_card_to_battlefield(1, catalog::birds_of_paradise());
    g.clear_sickness(bird);
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let opt = g.add_card_to_hand(1, catalog::opt());
    seat(&mut g, 1);
    assert!(g.perform_action(cast_plain(opt, None)).is_err());
    assert!(g.perform_action(ability(bird, 0, None)).is_err(), "a mana ability is an ability");
    g.perform_action(ability(land, 0, None)).expect("a land");
    let _ = Color::Green;
}

/// CR 104.4c — Divine Intervention's last counter draws the game.
#[test]
fn cr_104_4c_divine_intervention_draws_the_game() {
    let mut g = game(2);
    let d = g.add_card_to_battlefield(0, catalog::divine_intervention());
    g.battlefield_find_mut(d).unwrap().add_counters(CounterType::Intervention, 1);
    for _ in 0..80 {
        if g.game_over.is_some() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.game_over, Some(None));
}

/// CR 305.2 / 119.4 — Glacial Chasm under Solemnity: no age counter, nothing
/// to pay, and damage stays prevented.
#[test]
fn cr_702_24a_cumulative_upkeep_without_counters() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::solemnity());
    let chasm = g.add_card_to_battlefield(0, catalog::glacial_chasm());
    let life = g.players[0].life;
    for _ in 0..2 {
        while !(g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        next_turn(&mut g);
        while !(g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
    }
    assert!(g.battlefield_find(chasm).is_some());
    play(&mut g, 1, catalog::flame_rift(), None);
    assert_eq!(g.players[0].life, life);
}
