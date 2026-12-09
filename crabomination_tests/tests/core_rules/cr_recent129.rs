//! "Put them back in any order" is the effect controller's choice (CR 109.5:
//! "you" is the controller), even over another player's library — Portent,
//! Natural Selection, Tahngarth's Glare, Drafna's Restoration, Ransack,
//! Precognition. And CR 604.3:
//! a characteristic-defining P/T works off the battlefield (Dodgy Jalopy's
//! scavenge reads it from exile).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, DeciderKind, Decision, DecisionAnswer, ScryMode};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;
use std::sync::{Arc, Mutex};

/// Records who orders each block (and its size) and reverses it; with a
/// bottom bucket on offer, the first card goes there instead. Says yes to a may, but not to a shuffle.
struct Reverse(Arc<Mutex<Vec<(usize, usize)>>>);
impl Decider for Reverse {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        if let Decision::Scry { player, cards, mode } = d {
            self.0.lock().unwrap().push((*player, cards.len()));
            let ids = cards.iter().map(|c| c.0);
            if *mode == ScryMode::Scry {
                return DecisionAnswer::ScryOrder { kept_top: ids.clone().skip(1).collect(), bottom: ids.take(1).collect() };
            }
            return DecisionAnswer::ScryOrder { kept_top: ids.rev().collect(), bottom: vec![] };
        }
        if let Decision::OptionalTrigger { description, .. } = d {
            return DecisionAnswer::Bool(!description.contains("shuffle"));
        }
        AutoDecider.decide(d)
    }
    fn kind(&self) -> DeciderKind {
        DeciderKind::Scripted { answers: vec![], asked: vec![] }
    }
}

/// Each arrangement the decider saw: (the arranging seat, how many cards).
type Asks = Arc<Mutex<Vec<(usize, usize)>>>;

fn pod(n: usize) -> (GameState, Asks) {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..6 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    g.decider = Box::new(Reverse(log.clone()));
    (g, log)
}

fn flood(g: &mut GameState) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 20);
    }
    g.players[0].mana_pool.add_colorless(20);
}

fn cast(g: &mut GameState, id: CardId, targets: &[Target]) {
    flood(g);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(g);
}

fn top(g: &GameState, seat: usize, n: usize) -> Vec<CardId> {
    g.players[seat].library.iter().take(n).map(|c| c.id).collect()
}

/// Bug fix: `RearrangeTop` over a target player's library asked that player
/// to order it; the caster does ("look at the top three cards of target
/// player's library, then put them back in any order").
#[test]
fn the_caster_orders_a_target_players_top_cards() {
    for spell in [catalog::portent, catalog::natural_selection] {
        let (mut g, log) = pod(3);
        let before = top(&g, 2, 3);
        let s = g.add_card_to_hand(0, spell());
        cast(&mut g, s, &[Target::Player(2)]);
        assert_eq!(log.lock().unwrap().first(), Some(&(0, 3)), "seat 0 orders seat 2's top three");
        assert_eq!(top(&g, 2, 3), before.into_iter().rev().collect::<Vec<_>>());
    }
}

/// Tahngarth's Glare: you order the opponent's top three; that player orders
/// yours.
#[test]
fn tahngarths_glare_each_side_orders_the_others_library() {
    let (mut g, log) = pod(3);
    let mine = top(&g, 0, 3);
    let theirs = top(&g, 1, 3);
    let s = g.add_card_to_hand(0, catalog::tahngarths_glare());
    cast(&mut g, s, &[Target::Player(1)]);
    assert_eq!(*log.lock().unwrap(), vec![(0, 3), (1, 3)]);
    assert_eq!(top(&g, 1, 3), theirs.into_iter().rev().collect::<Vec<_>>());
    assert_eq!(top(&g, 0, 3), mine.into_iter().rev().collect::<Vec<_>>());
}

/// Drafna's Restoration: the artifact cards are its targets (a creature card
/// beside them stays), and the caster orders them on the owner's library.
#[test]
fn drafnas_restoration_targets_artifact_cards_and_the_caster_orders_them() {
    let (mut g, log) = pod(3);
    let a = g.add_card_to_graveyard(2, catalog::sol_ring());
    let b = g.add_card_to_graveyard(2, catalog::arcane_signet());
    let bear = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    let s = g.add_card_to_hand(0, catalog::drafnas_restoration());
    cast(&mut g, s, &[Target::Player(2), Target::Permanent(a), Target::Permanent(b)]);
    // Moved one at a time: b above a; the caster's reversal puts a first.
    assert_eq!(top(&g, 2, 2), vec![a, b]);
    assert_eq!(log.lock().unwrap().first(), Some(&(0, 2)));
    assert!(g.players[2].graveyard.iter().any(|c| c.id == bear), "the creature card stays");
}

/// CR 604.3 — Dodgy Jalopy's power is a CDA, so it holds in exile: scavenge
/// puts counters equal to the greatest mana value among your creatures.
#[test]
fn cr_604_3_dodgy_jalopy_scavenges_its_defined_power() {
    let (mut g, _) = pod(2);
    let jalopy = g.add_card_to_graveyard(0, catalog::dodgy_jalopy());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::craterhoof_behemoth());
    flood(&mut g);
    let index = catalog::dodgy_jalopy().activated_abilities.iter().position(|a| a.from_graveyard).expect("scavenge");
    g.perform_action(GameAction::ActivateAbility {
        card_id: jalopy,
        ability_index: index,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("scavenge");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).expect("bear").counter_count(CounterType::PlusOnePlusOne), 8);
}

/// Ransack: the caster sends any number of a target player's top five to the
/// bottom — a look, not a scry.
#[test]
fn ransack_lets_the_caster_bottom_a_target_players_cards() {
    let (mut g, log) = pod(3);
    let before = top(&g, 1, 5);
    let s = g.add_card_to_hand(0, catalog::ransack());
    cast(&mut g, s, &[Target::Player(1)]);
    assert_eq!(*log.lock().unwrap(), vec![(0, 5)]);
    assert_eq!(top(&g, 1, 4), before[1..].to_vec());
    assert_eq!(g.players[1].library.last().map(|c| c.id), Some(before[0]), "the first card went to the bottom");
}

/// Precognition: its controller looks at an opponent's top card and may
/// bottom it.
#[test]
fn precognition_bottoms_an_opponents_top_card() {
    let (mut g, log) = pod(2);
    g.add_card_to_battlefield(0, catalog::precognition());
    let first = top(&g, 1, 1)[0];
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(*log.lock().unwrap(), vec![(0, 1)]);
    assert_eq!(g.players[1].library.last().map(|c| c.id), Some(first));
}

/// CR 604.3 — a target filter reads a graveyard card's CDA power: Tarmogoyf
/// with four card types in graveyards is a 4/5 there, not "power 2 or less".
#[test]
fn cr_604_3_a_graveyard_filter_reads_the_cda_power() {
    use crabomination::card::SelectionRequirement as R;
    let (mut g, _) = pod(2);
    let goyf = g.add_card_to_graveyard(0, catalog::tarmogoyf());
    for def in [catalog::lightning_bolt(), catalog::sol_ring(), catalog::island()] {
        g.add_card_to_graveyard(1, def);
    }
    let small = R::Creature.and(R::PowerAtMost(2));
    assert!(!g.evaluate_requirement_static(&small, &Target::Permanent(goyf), 0, None));
    assert!(g.evaluate_requirement_static(&R::Creature.and(R::PowerAtLeast(4)), &Target::Permanent(goyf), 0, None));
}

/// CR 604.3 — the hidden-zone walker too: a library search for "a creature
/// card with power 2 or less" can't find a Tarmogoyf that is a 3/4 there.
#[test]
fn cr_604_3_a_library_card_filter_reads_the_cda_power() {
    use crabomination::card::SelectionRequirement as R;
    let (mut g, _) = pod(2);
    let goyf = g.add_card_to_library(0, catalog::tarmogoyf());
    for def in [catalog::lightning_bolt(), catalog::sol_ring(), catalog::island()] {
        g.add_card_to_graveyard(1, def);
    }
    let card = g.players[0].library.iter().find(|c| c.id == goyf).expect("goyf").clone();
    let small = R::Creature.and(R::PowerAtMost(2));
    let lib = &g.players[0].library;
    let here = lib.iter().find(|c| c.id == goyf).expect("goyf");
    assert!(!g.evaluate_requirement_on_card(&small, here, 0));
    // A detached copy (an LKI snapshot) keeps its own P/T.
    assert!(g.evaluate_requirement_on_card(&small, &card, 0));
}

/// CR 604.3 — "greatest power among … creature cards in your graveyard"
/// (Ambitious Dragonborn) reads a graveyard Tarmogoyf's CDA, not its printed 0.
#[test]
fn cr_604_3_ambitious_dragonborn_counts_a_graveyard_goyf() {
    let (mut g, _) = pod(2);
    g.add_card_to_graveyard(0, catalog::tarmogoyf());
    for def in [catalog::lightning_bolt(), catalog::sol_ring(), catalog::island()] {
        g.add_card_to_graveyard(1, def);
    }
    let d = g.add_card_to_hand(0, catalog::ambitious_dragonborn());
    cast(&mut g, d, &[]);
    // Creature, instant, artifact, land in graveyards: Tarmogoyf is a 4/5.
    assert_eq!(g.battlefield_find(d).expect("dragonborn").counter_count(CounterType::PlusOnePlusOne), 4);
}

/// Bug fix: "look at the top X cards of target opponent's library. Exile one
/// of those cards" (Sealed Fate) asked the opponent which; the caster picks.
#[test]
fn sealed_fate_the_caster_picks_the_exile() {
    let (mut g, _) = pod(2);
    g.decider = Box::new(AutoDecider);
    g.players[0].wants_ui = true;
    let s = g.add_card_to_hand(0, catalog::sealed_fate());
    flood(&mut g);
    g.perform_action(GameAction::CastSpell {
        card_id: s,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(2),
    })
    .expect("cast");
    for _ in 0..4 {
        if g.pending_decision.is_some() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    let pending = g.pending_decision.as_ref().expect("the caster is asked");
    assert!(matches!(&pending.decision, Decision::ChooseCards { prompt, .. } if prompt.contains("Exile")));
}
