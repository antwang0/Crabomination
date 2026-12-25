//! `decks::restricted` (the banned and restricted paper cards), `decks::alchemy_p`, and Unfinity's stragglers.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::catalog::sets::all_factories::{is_digital_only, is_playtest};
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::format::{DeckError, Format, validate_deck};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn draws(g: &mut GameState, seat: usize, count: i32) {
    let source = bury(g, seat, catalog::island());
    resolve(g, &Effect::Draw { who: Selector::You, amount: Value::Const(count) }, source, seat);
}

fn plays(g: &mut GameState, seat: usize) -> bool {
    let id = hand(g, seat, catalog::forest());
    g.priority.player_with_priority = seat;
    let ok = g.perform_action(GameAction::PlayLand(id)).is_ok();
    drain_stack(g);
    ok
}

/// Lands, then hands, then creatures come down to the fewest any player has.
#[test]
fn balance_levels_the_table() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::island());
        ready(&mut g, 1, catalog::grizzly_bears());
        hand(&mut g, 1, catalog::island());
    }
    ready(&mut g, 0, catalog::plains());
    cast(&mut g, catalog::balance(), &[]);
    let of = |g: &GameState, land: bool| g.battlefield.iter().filter(|c| c.controller == 1 && c.definition.is_land() == land).count();
    assert_eq!((of(&g, true), of(&g, false), cards(&g, 1)), (1, 0, 0));
}

/// Any number of lands, and every one past the first hurts (CR 305.2).
#[test]
fn fastbond_charges_for_every_land_past_the_first() {
    let mut g = pod(2);
    assert!(plays(&mut g, 0) && !plays(&mut g, 0));
    g.players[0].lands_played_this_turn = 0;
    ready(&mut g, 0, catalog::fastbond());
    assert!((0..5).all(|_| plays(&mut g, 0)));
    assert_eq!(life(&g, 0), 16);
    g.active_player_idx = 1;
    assert!(plays(&mut g, 1) && !plays(&mut g, 1), "yours alone");
}

/// CR 104.4b — landfall off lands a player chose to play is no mandatory loop, however long.
#[test]
fn choosing_to_play_lands_is_no_mandatory_loop() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fastbond());
    ready(&mut g, 0, catalog::rampaging_baloths());
    g.players[0].life = 900;
    // Twice the watchdog's `GROWTH_LOOP_DRAW_RESOLUTIONS`.
    assert!((0..800).all(|_| {
        g.battlefield.retain(|c| !c.is_token && !c.definition.is_land());
        plays(&mut g, 0)
    }));
    assert!(g.game_over.is_none());
}

#[test]
fn paradox_engine_untaps_all_but_lands() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::paradox_engine());
    let (ring, land) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::forest()));
    for id in [ring, land] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(!tapped(&g, ring) && tapped(&g, land));
}

/// CR 614.10 — the skipped turn untaps it, the extra turn follows; declined, the Vault stays tapped.
#[test]
fn time_vault_trades_a_turn_for_a_turn() {
    for skip in [true, false] {
        let mut g = pod(2);
        let vault = enters(&mut g, 0, catalog::time_vault());
        assert!(tapped(&g, vault));
        until(&mut g, 1, TurnStep::PreCombatMain);
        script(&mut g, [DecisionAnswer::Bool(skip)]);
        let turn = g.turn_number;
        while g.turn_number == turn {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!((g.active_player_idx, tapped(&g, vault)), if skip { (1, false) } else { (0, true) });
        if !skip {
            continue;
        }
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert!(!tapped(&g, vault), "it doesn't untap, and needn't");
        assert!(activate(&mut g, vault, 0, &[]));
        assert_eq!(g.players[0].extra_turns, 1);
        let turn = g.turn_number;
        while g.turn_number == turn {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.active_player_idx, 0);
    }
}

#[test]
fn jeweled_lotus_pays_for_a_commander_alone() {
    let mut g = edh(2);
    let lotus = ready(&mut g, 0, catalog::jeweled_lotus());
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::ActivateAbility {
        card_id: lotus,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, lotus));
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let cast = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast.clone()).is_err());
    g.players[0].commanders.push(bear);
    assert_eq!(g.players[0].mana_pool.restricted_total(), 3);
}

/// The draws past the first of a draw step are Treasures; the draw step's own stands (CR 614.6).
#[test]
fn hullbreacher_turns_extra_draws_into_treasure() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hullbreacher());
    draws(&mut g, 1, 3);
    assert_eq!((cards(&g, 1), named(&g, "Treasure")), (0, 3));
    draws(&mut g, 0, 1);
    assert_eq!((cards(&g, 0), named(&g, "Treasure")), (1, 3));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 1), named(&g, "Treasure")), (1, 3));
}

/// Playtest cards are in no format's pool, Arena's new ones in no paper one, the banned ones known as banned.
#[test]
fn the_fences_hold() {
    assert!(is_playtest("Potatoes") && !is_playtest("Balance"));
    assert!(is_digital_only("Tecton, Malignant Ruin") && !is_digital_only("Blorbian Buddy"));
    let deck = |card| {
        let mut deck = vec![catalog::island(); 59];
        deck.push(card);
        deck
    };
    assert_eq!(
        validate_deck(&deck(catalog::novellamental()), Format::Vintage),
        Err(vec![DeckError::PlaytestCard { card_name: "Novellamental" }])
    );
    assert!(validate_deck(&deck(catalog::novellamental()), Format::Freeform).is_ok());
    assert!(validate_deck(&deck(catalog::balance()), Format::Vintage).is_ok());
    assert!(validate_deck(&deck(catalog::balance()), Format::Legacy).is_err());
}

// ── Arena's ──────────────────────────────────────────────────────────────────

#[test]
fn abyssal_lotus_waits_for_descend_eight() {
    let mut g = pod(2);
    let lotus = enters(&mut g, 0, catalog::abyssal_lotus());
    assert!(tapped(&g, lotus));
    g.battlefield_find_mut(lotus).unwrap().tapped = false;
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    assert!(!activate(&mut g, lotus, 0, &[]));
    bury(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, lotus, 0, &[]) && exiled(&g, lotus));
}

#[test]
fn calmwater_mentor_finds_two_small_creatures() {
    let mut g = pod(2);
    let small = [catalog::grizzly_bears(), catalog::llanowar_elves()].map(|c| g.add_card_to_library(0, c));
    let big = g.add_card_to_library(0, catalog::craw_wurm());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(small[0])), DecisionAnswer::Search(Some(small[1]))]);
    enters(&mut g, 0, catalog::calmwater_mentor());
    assert!(small.iter().all(|&id| in_hand(&g, 0, id)) && !in_hand(&g, 0, big));
}

/// One of the lands discarded together comes back tapped at the end step.
#[test]
fn goramou_brings_a_discarded_land_back() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::goramou_the_coral_taken());
    assert_eq!(named(&g, "Blood"), 1);
    let lands = [hand(&mut g, 0, catalog::forest()), hand(&mut g, 0, catalog::forest())];
    script(&mut g, [DecisionAnswer::Discard(lands.to_vec()), yes(), DecisionAnswer::Cards(vec![lands[0]])]);
    let source = bury(&mut g, 0, catalog::island());
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::Const(2), random: false }, source, 0);
    assert_eq!(lands.iter().filter(|&&id| exiled(&g, id)).count(), 1);
    end_step(&mut g, 0);
    assert_eq!(lands.iter().filter(|&&id| on_board(&g, id) && tapped(&g, id)).count(), 1);
}

#[test]
fn ring_of_unity_makes_every_artifact_a_rock() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::ring_of_unity());
    let top = ready(&mut g, 0, catalog::ornithopter());
    for id in [ring, top] {
        assert!(activate(&mut g, id, 0, &[]) && tapped(&g, id));
    }
}

#[test]
fn shimmering_citadel_exhausts_once() {
    let mut g = pod(2);
    let citadel = enters(&mut g, 0, catalog::shimmering_citadel());
    assert!(tapped(&g, citadel));
    g.battlefield_find_mut(citadel).unwrap().tapped = false;
    assert!(activate(&mut g, citadel, 2, &[]));
    assert_eq!((cards(&g, 0), life(&g, 0), count(&g, citadel, CounterType::Depletion)), (2, 21, 1));
    g.battlefield_find_mut(citadel).unwrap().tapped = false;
    assert!(!activate(&mut g, citadel, 2, &[]) && activate(&mut g, citadel, 0, &[]));
}

#[test]
fn tecton_draws_for_other_sacrifices() {
    let mut g = pod(2);
    for _ in 0..5 {
        bury(&mut g, 0, catalog::forest());
    }
    bury(&mut g, 0, catalog::lightning_bolt());
    let tecton = hand(&mut g, 0, catalog::tecton_malignant_ruin());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Black, 3);
    let cast = GameAction::CastSpell { card_id: tecton, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("five permanent cards make it {1}{B}{B}");
    drain_stack(&mut g);
    let sac = |g: &mut GameState, id| resolve(g, &Effect::SacrificePermanent { what: Selector::This }, id, 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    sac(&mut g, bear);
    assert_eq!(cards(&g, 0), 1);
    sac(&mut g, tecton);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn case_of_the_lost_witness_hides_four_fblthps() {
    let mut g = pod(2);
    let case = enters(&mut g, 0, catalog::case_of_the_lost_witness());
    let library = g.players[0].library.iter().chain(g.players[0].hand.iter());
    assert_eq!(library.filter(|c| c.definition.name == "Fblthp, the Lost").count(), 4);
    assert_eq!(cards(&g, 0), 1);
    let top = on_top(&mut g, 0, catalog::grizzly_bears());
    let play = |g: &mut GameState| cast_x(g, top, &[], None, None);
    assert!(!play(&mut g.clone()));
    ready(&mut g, 0, catalog::fblthp_the_lost());
    g.process_case_solves(&mut vec![]);
    assert!(g.battlefield_find(case).unwrap().case_solved);
    g.step = TurnStep::PreCombatMain;
    assert!(play(&mut g) && on_board(&g, top));
}

#[test]
fn euru_forages_for_a_chitterspitter_and_feeds_it() {
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes(), yes()]);
    let euru = enters(&mut g, 0, catalog::euru_acorn_scrounger());
    g.clear_sickness(euru);
    assert_eq!(named(&g, "Chitterspitter"), 1);
    let fodder = {
        let source = bury(&mut g, 0, catalog::island());
        let treasure = Effect::CreateToken {
            who: crabomination::effect::PlayerRef::You,
            count: Value::Const(1),
            definition: std::sync::Arc::new(crabomination::game::effects::treasure_token()),
        };
        resolve(&mut g, &treasure, source, 0);
        tokens(&g, 0)[0]
    };
    assert!(attack(&mut g, euru, 1));
    combat(&mut g);
    assert!(!on_board(&g, fodder));
    let spitter = g.battlefield.iter().find(|c| c.definition.name == "Chitterspitter").unwrap().id;
    assert_eq!(count(&g, spitter, CounterType::Acorn), 1);
}

#[test]
fn perforator_crocodile_wounds_each_of_theirs() {
    let mut g = pod(2);
    let theirs = [catalog::craw_wurm(), catalog::hill_giant()].map(|c| ready(&mut g, 1, c));
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    enters(&mut g, 0, catalog::perforator_crocodile());
    assert_eq!(theirs.map(|id| pt(&g, id)), [(4, 2), (1, 1)]);
    assert_eq!((pt(&g, mine), named(&g, "Stab Wound")), ((6, 4), 2));
}

/// The one who went first scries; on the draw it may untap instead.
#[test]
fn forsaken_crossroads_untaps_on_the_draw() {
    for first in [0, 1] {
        let mut g = pod(2);
        g.starting_player = first;
        let untap = (first == 1).then(|| yes());
        script(&mut g, [DecisionAnswer::Color(Color::Green)].into_iter().chain(untap));
        let land = enters(&mut g, 0, catalog::forsaken_crossroads());
        assert_eq!(tapped(&g, land), first == 0);
    }
}

// ── Unfinity ─────────────────────────────────────────────────────────────────

/// `def`'s visit ability, resolved for seat 0.
fn visit(g: &mut GameState, def: crabomination::card::CardDefinition, target: Option<Target>) {
    let effect = def.triggered_abilities[0].effect.clone();
    let id = ready(g, 0, def);
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(id, 0, target);
    ctx.source = Some(id);
    let ev = g.resolve_effect(&effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

#[test]
fn hall_of_mirrors_copies_until_the_turn_ends() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    visit(&mut g, catalog::hall_of_mirrors(), Some(perm(wurm)));
    assert_eq!((pt(&g, bear), pt(&g, theirs)), ((6, 4), (2, 2)));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn haunted_house_lends_a_body_for_a_turn() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    visit(&mut g, catalog::haunted_house(), Some(perm(wurm)));
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(exiled(&g, wurm));
}

#[test]
fn tickets_from_a_buddy_and_from_turbotubes() {
    let mut g = pod(2);
    let (buddy, tubes) = (ready(&mut g, 0, catalog::blorbian_buddy()), ready(&mut g, 0, catalog::ticket_turbotubes()));
    assert!(activate(&mut g, buddy, 0, &[]) && activate(&mut g, tubes, 1, &[]));
    assert_eq!(g.players[0].tickets, 2);
}

#[test]
fn down_for_repairs_takes_a_card_and_a_ride() {
    let mut g = pod(2);
    let ride = ready(&mut g, 1, catalog::balloon_stand());
    let mine = ready(&mut g, 0, catalog::balloon_stand());
    hand(&mut g, 1, catalog::island());
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::down_for_repairs(), &[Target::Player(1), perm(mine)]));
    assert!(legal(&g, catalog::down_for_repairs(), &[Target::Player(1)]));
    cast(&mut g, catalog::down_for_repairs(), &[Target::Player(1), perm(ride)]);
    assert!(in_graveyard(&g, 1, bear) && !on_board(&g, ride) && on_board(&g, mine) && cards(&g, 1) == 1);
}
