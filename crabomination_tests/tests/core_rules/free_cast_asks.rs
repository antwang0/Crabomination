//! CR 601.2c / 608.2d — a spell cast as an effect resolves is its caster's: a
//! prompting seat says whether to cast it and names its target, wherever the
//! card is cast from (`game/effects/immediate_cast.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, SelectionRequirement as R, Zone};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// Three seats, seat 0 at a UI and about to act.
fn table() -> GameState {
    let mut g = multi_player_game(3);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].wants_ui = true;
    g
}

/// Seat 0 casts a free sorcery reading `effect`, up to its first question.
fn resolve(g: &mut GameState, effect: Effect) {
    let def = CardDefinition {
        name: "Test Rite",
        card_types: vec![CardType::Sorcery],
        effect,
        ..Default::default()
    };
    let card_id = g.add_card_to_hand(0, def);
    let cast = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("the rite");
    drain_stack(g);
}

fn answer(g: &mut GameState, answers: &[DecisionAnswer]) {
    for a in answers {
        g.submit_decision(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    }
}

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

fn at(seat: usize) -> DecisionAnswer {
    DecisionAnswer::Target(Target::Player(seat))
}

fn pick(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Cards(vec![id])
}

fn lives(g: &GameState) -> [i32; 3] {
    [g.players[0].life, g.players[1].life, g.players[2].life]
}

fn cast_free(what: Selector, source_zone: Zone) -> Effect {
    Effect::CastWithoutPayingImmediate {
        what,
        source_zone,
        exile_after: false,
        copy: false,
        reduce_generic: 0,
        pay_own_cost: false,
    }
}

fn in_graveyard(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter }
}

/// CR 608.2d — each card a loop offers is accepted or declined, and aimed, on
/// its own; the offers after a pause aren't lost.
#[test]
fn cr_608_2d_each_offered_spell_is_accepted_and_aimed() {
    let mut g = table();
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let offers = Effect::ForEach {
        selector: in_graveyard(R::HasCardType(CardType::Instant)),
        body: Box::new(cast_free(Selector::TriggerSource, Zone::Graveyard)),
    };
    resolve(&mut g, offers);
    answer(&mut g, &[yes(), at(1), DecisionAnswer::Bool(false), yes(), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 17]);
}

/// The same offers to a seat nobody plays: every one is taken, unasked.
#[test]
fn a_headless_seat_takes_every_offer() {
    let mut g = table();
    g.players[0].wants_ui = false;
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let offers = Effect::ForEach {
        selector: in_graveyard(R::HasCardType(CardType::Instant)),
        body: Box::new(cast_free(Selector::TriggerSource, Zone::Graveyard)),
    };
    resolve(&mut g, offers);
    assert_eq!(lives(&g).iter().sum::<i32>(), 60 - 9);
}

/// A duel's bot seat prompts too, and keeps the engine's pick its nets were
/// trained on; a player tapping their own mana is asked there as well.
#[test]
fn a_duels_bot_seat_is_not_asked() {
    for human in [false, true] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = human;
        let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
        resolve(&mut g, cast_free(Selector::ExactObjects(vec![bolt]), Zone::Graveyard));
        assert_eq!(g.pending_decision.is_some(), human);
    }
}

/// CR 601.2c — "cast any number of them in any order": the caster picks the
/// order, the budget shrinks with each cast, and stopping early is allowed.
#[test]
fn cr_601_2c_any_number_in_any_order_is_the_casters() {
    let mut g = table();
    let bolts: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::lightning_bolt())).collect();
    let rite = |cap| Effect::CastAnyOrderWithoutPaying {
        what: in_graveyard(R::HasCardType(CardType::Instant)),
        source_zone: Zone::Graveyard,
        filter: None,
        cap,
        total_mana_value: None,
        exile_after: true,
    };
    resolve(&mut g, rite(Some(Value::Const(2))));
    answer(&mut g, &[pick(bolts[2]), at(2), pick(bolts[0]), at(1)]);
    assert!(g.pending_decision.is_none(), "two were the cap");
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 17]);
    assert!(g.exile.iter().any(|c| c.id == bolts[2]) && g.exile.iter().any(|c| c.id == bolts[0]));
    resolve(&mut g, rite(None));
    answer(&mut g, &[DecisionAnswer::Cards(vec![])]);
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolts[1]));
}

/// CR 401.4 — the cards revealed on the way go to the bottom once the cast is
/// settled, not while its target is being named.
#[test]
fn cr_401_4_the_rest_are_bottomed_after_the_revealed_cast() {
    let mut g = table();
    for def in [catalog::island(), catalog::lightning_bolt(), catalog::swamp()] {
        g.add_card_to_library(0, def);
    }
    let bolt = g.players[0].library[1].id;
    resolve(&mut g, Effect::RevealUntilMayCastFree { max_mv: Value::Const(3), filter: None });
    answer(&mut g, &[pick(bolt), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 20, 17]);
    let library: Vec<&str> = g.players[0].library.iter().map(|c| c.definition.name).collect();
    assert_eq!(library, ["Swamp", "Island"]);
}

/// CR 601.2c — a graveyard card is as much a target as a permanent is.
#[test]
fn cr_601_2c_a_free_reanimation_names_its_graveyard_card() {
    let mut g = table();
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.add_card_to_graveyard(2, catalog::craw_wurm());
    let spell = g.add_card_to_hand(0, catalog::reanimate());
    resolve(&mut g, Effect::CastFromHandWithoutPaying { filter: None });
    answer(&mut g, &[pick(spell), DecisionAnswer::Target(Target::Permanent(bear))]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.controller == 0));
}

/// CR 704.5e — a declined copy ceases to exist.
#[test]
fn cr_704_5e_a_declined_copy_ceases_to_exist() {
    let mut g = table();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let copy = Effect::CastWithoutPayingImmediate {
        what: Selector::ExactObjects(vec![bolt]),
        source_zone: Zone::Graveyard,
        exile_after: false,
        copy: true,
        reduce_generic: 0,
        pay_own_cost: false,
    };
    resolve(&mut g, copy.clone());
    answer(&mut g, &[DecisionAnswer::Bool(false)]);
    assert!(g.players[0].hand.is_empty() && g.exile.is_empty());
    resolve(&mut g, copy);
    answer(&mut g, &[yes(), at(1)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 20]);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "the card itself stays");
}

/// Offer `id`, in seat 0's hand, as a free cast.
fn offer(g: &mut GameState, id: CardId) {
    resolve(g, cast_free(Selector::ExactObjects(vec![id]), Zone::Hand));
}

/// CR 601.2c — a free cast is a cast: every slot is aimed and a mode is chosen,
/// by a seat nobody plays too. The engine named slot 0 alone and ran mode 0.
#[test]
fn cr_601_2c_a_headless_free_cast_fills_every_slot() {
    let mut g = table();
    g.players[0].wants_ui = false;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bite = g.add_card_to_hand(0, catalog::rabid_bite());
    offer(&mut g, bite);
    assert!(g.battlefield_find(bear).is_some());
    assert!(g.battlefield_find(prey).is_none(), "the bite's second target");
    // Two modes of Cryptic Command: there is no spell to counter.
    let theirs = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let command = g.add_card_to_hand(0, catalog::cryptic_command());
    offer(&mut g, command);
    assert!(g.battlefield_find(theirs).is_none(), "returned to hand");
    assert_eq!(g.stack.len(), 0);
}

/// CR 700.2a — a mode with no legal target can't be chosen.
#[test]
fn cr_700_2a_a_free_modal_cast_skips_a_mode_with_no_target() {
    let mut g = table();
    g.players[0].wants_ui = false;
    let mut spell = catalog::boros_charm();
    let Effect::ChooseMode(modes) = &mut spell.effect else { panic!("a charm") };
    modes.swap(0, 2);
    let charm = g.add_card_to_hand(0, spell);
    offer(&mut g, charm);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == charm), "cast with a mode it could take");
    let mut only = catalog::boros_charm();
    let Effect::ChooseMode(modes) = &mut only.effect else { panic!("a charm") };
    modes.drain(..2);
    let stuck = g.add_card_to_hand(0, only);
    offer(&mut g, stuck);
    assert!(g.players[0].hand.iter().any(|c| c.id == stuck), "no creature: it can't be cast");
}

/// CR 601.2b-c — a prompting caster names the mode and each target in turn.
#[test]
fn cr_601_2b_a_prompted_free_cast_names_modes_and_every_target() {
    let mut g = table();
    let mine = [g.add_card_to_battlefield(0, catalog::grizzly_bears()), g.add_card_to_battlefield(0, catalog::llanowar_elves())];
    let prey = [g.add_card_to_battlefield(1, catalog::grizzly_bears()), g.add_card_to_battlefield(2, catalog::llanowar_elves())];
    let bite = g.add_card_to_hand(0, catalog::rabid_bite());
    offer(&mut g, bite);
    answer(
        &mut g,
        &[yes(), DecisionAnswer::Target(Target::Permanent(mine[1])), DecisionAnswer::Target(Target::Permanent(prey[1]))],
    );
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey[0]).is_some() && g.battlefield_find(prey[1]).is_none());

    let charm = g.add_card_to_hand(0, catalog::boros_charm());
    offer(&mut g, charm);
    answer(&mut g, &[yes()]);
    let Some(crabomination::decision::Decision::ChooseOption { options, .. }) = g.pending_decision.as_ref().map(|p| &p.decision)
    else {
        panic!("the mode first: {:?}", g.pending_decision)
    };
    assert_eq!(options.len(), 3);
    answer(&mut g, &[DecisionAnswer::Amount(0), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 20, 16]);
}

/// CR 107.3a — an effect's cast that pays for {X} lets its caster choose it.
#[test]
fn cr_107_3a_a_paid_immediate_cast_chooses_x() {
    for ui in [false, true] {
        let mut g = table();
        g.players[0].wants_ui = ui;
        for _ in 0..4 {
            g.add_card_to_battlefield(0, catalog::mountain());
        }
        let blaze = g.add_card_to_hand(0, catalog::blaze());
        let Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, .. } =
            cast_free(Selector::ExactObjects(vec![blaze]), Zone::Hand)
        else {
            unreachable!()
        };
        resolve(
            &mut g,
            Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, reduce_generic: 0, pay_own_cost: true },
        );
        if ui {
            answer(&mut g, &[yes(), DecisionAnswer::Amount(2), at(1)]);
            drain_stack(&mut g);
        }
        assert_eq!(60 - lives(&g).iter().sum::<i32>(), if ui { 2 } else { 3 });
    }
}

/// CR 118.8d / 702.172a — a Spree spell cast without paying its mana cost still
/// takes a mode or more and pays for each: Explosive Derailment's cost {2}
/// apiece. With too little mana for one, it can't be cast.
#[test]
fn cr_702_172a_a_free_spree_cast_pays_for_its_modes() {
    for (lands, bear_dies, ring_dies) in [(1, false, false), (2, true, false), (5, true, true)] {
        for ui in [false, true] {
            let mut g = table();
            g.players[0].wants_ui = ui;
            let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
            for _ in 0..lands {
                g.add_card_to_battlefield(0, catalog::mountain());
            }
            let spell = g.add_card_to_hand(0, catalog::explosive_derailment());
            offer(&mut g, spell);
            if ui {
                answer(&mut g, &[yes()]);
                while g.pending_decision.is_some() {
                    let first = g.pending_decision.as_ref().map(|p| match &p.decision {
                        crabomination::decision::Decision::ChooseTarget { legal, .. } => DecisionAnswer::Target(legal[0].clone()),
                        _ => DecisionAnswer::Amount(0),
                    });
                    answer(&mut g, &[first.unwrap()]);
                }
                drain_stack(&mut g);
            }
            let at = format!("{lands} lands, ui {ui}");
            assert_eq!(g.battlefield_find(bear).is_none(), bear_dies, "{at}");
            assert_eq!(g.battlefield_find(ring).is_none(), ring_dies, "{at}");
            assert_eq!(g.players[0].hand.iter().any(|c| c.id == spell), !bear_dies, "{at}: uncast");
            let paid = 2 * (usize::from(bear_dies) + usize::from(ring_dies));
            assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.tapped).count(), paid, "{at}");
        }
    }
}
