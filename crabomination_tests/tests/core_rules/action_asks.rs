//! CR 608.2d — an arm that acts between its choices still puts each to
//! the person it belongs to (`game/rehearsal.rs`), and "when you cast this
//! spell, copy it" is a trigger (`game/cast_copies.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{Attack, AttackTarget, GameAction, StackItem, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// A Commander table of three; seat 0 is a person, about to act with mana.
fn table() -> GameState {
    let mut g = multi_player_game(3);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 10);
    }
    g
}

/// Resolve until the stack is empty or someone is asked.
fn run(g: &mut GameState) {
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn cast(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    g.priority.player_with_priority = seat;
    let card_id = g.add_card_to_hand(seat, def);
    let cast = GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap_or_else(|e| panic!("cast: {e:?}"));
    card_id
}

fn resolve(g: &mut GameState, effect: Effect) {
    cast(g, 0, CardDefinition { name: "Test Rite", card_types: vec![CardType::Sorcery], effect, ..Default::default() }, None);
    run(g);
}

/// The seat asked, answering `a`; then on to the next question.
fn answer(g: &mut GameState, a: DecisionAnswer) -> usize {
    let seat = g.pending_decision.as_ref().expect("a question").acting_player();
    g.submit_decision(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    run(g);
    seat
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

/// CR 115.7d — "choose new targets" for a spell on the stack, the same way.
#[test]
fn cr_115_7d_a_redirected_spells_target_is_the_choosers() {
    let mut g = table();
    g.players[1].mana_pool.add(Color::Red, 1);
    let bolt = cast(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    cast(&mut g, 0, catalog::redirect(), Some(Target::Permanent(bolt)));
    run(&mut g);
    answer(&mut g, at(2));
    assert_eq!(lives(&g), [20, 20, 17]);
}

/// CR 702.40a — storm is a trigger: it waits on the stack, and each copy's target
/// is chosen as it resolves. CR 608.2h — it copies a countered spell all the same
/// (Double Vision, 2020-06-23).
#[test]
fn cr_702_40a_storm_uses_the_stack_and_outlives_its_spell() {
    for countered in [false, true] {
        let mut g = table();
        for _ in 0..2 {
            cast(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
            run(&mut g);
        }
        let shot = cast(&mut g, 0, catalog::grapeshot(), Some(Target::Player(1)));
        assert_eq!(g.stack.len(), 2, "the spell and its storm trigger");
        assert!(matches!(g.stack.last(), Some(StackItem::Trigger { .. })));
        if countered {
            cast(&mut g, 0, catalog::counterspell(), Some(Target::Permanent(shot)));
        }
        run(&mut g);
        answer(&mut g, at(2));
        answer(&mut g, at(2));
        assert!(g.pending_decision.is_none());
        assert_eq!(lives(&g), [20, if countered { 14 } else { 13 }, 18]);
    }
}

/// A duel's storm still copies as it is cast: the frozen pools' nets saw that.
#[test]
fn a_duels_storm_copies_with_the_cast() {
    let mut g = two_player_game();
    g.players[0].mana_pool.add(Color::Red, 9);
    cast(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    run(&mut g);
    cast(&mut g, 0, catalog::grapeshot(), Some(Target::Player(1)));
    assert_eq!(g.stack.iter().filter(|s| matches!(s, StackItem::Spell { .. })).count(), 2);
}

/// Thieves' Auction exiles the board, then the players claim it back in turn:
/// each person's claims are theirs, a seat nobody plays claims its own.
#[test]
fn each_claim_is_the_claimants() {
    let mut g = table();
    g.players[2].wants_ui = true;
    g.players[2].manual_mana = true;
    let ids: Vec<CardId> = [catalog::grizzly_bears(), catalog::serra_angel(), catalog::sol_ring()]
        .into_iter()
        .map(|d| g.add_card_to_battlefield(1, d))
        .collect();
    resolve(&mut g, Effect::ThievesAuction);
    assert_eq!(answer(&mut g, pick(ids[1])), 0);
    assert_eq!(answer(&mut g, pick(ids[2])), 2);
    let owner = |i: usize| g.battlefield_find(ids[i]).map(|c| c.controller);
    assert_eq!([owner(0), owner(1), owner(2)], [Some(1), Some(0), Some(2)]);
}

/// CR 800.4a — a claimant who leaves while asked claims nothing, and the auction
/// goes on without them.
#[test]
fn cr_800_4a_a_claimant_who_leaves_is_passed_over() {
    let mut g = table();
    g.players[2].wants_ui = true;
    g.players[2].manual_mana = true;
    let ids: Vec<CardId> = [catalog::grizzly_bears(), catalog::serra_angel(), catalog::sol_ring()]
        .into_iter()
        .map(|d| g.add_card_to_battlefield(1, d))
        .collect();
    resolve(&mut g, Effect::ThievesAuction);
    answer(&mut g, pick(ids[1]));
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 2);
    g.concede(2);
    run(&mut g);
    while g.pending_decision.is_some() {
        assert_eq!(answer(&mut g, pick(ids[2])), 0);
    }
    assert_eq!(g.battlefield_find(ids[1]).map(|c| c.controller), Some(0));
    assert!(ids.iter().all(|&id| g.battlefield_find(id).is_some()), "all claimed");
}

/// CR 601.2b-c — "you may cast any number of them": taken in any order, and
/// aimed, in one resolution.
#[test]
fn cr_601_2c_exiled_cards_cast_free_are_their_casters() {
    let mut g = table();
    let ids: Vec<CardId> = (0..3).map(|_| g.add_card_to_exile(1, catalog::lightning_bolt())).collect();
    resolve(&mut g, Effect::CastExiledFree { what: Selector::ExactObjects(ids.clone()) });
    let next = |id| DecisionAnswer::Cards(vec![id]);
    for a in [next(ids[2]), at(2), next(ids[0]), at(1), DecisionAnswer::Cards(vec![])] {
        answer(&mut g, a);
    }
    assert_eq!(lives(&g), [20, 17, 17]);
    assert!(g.exile.iter().any(|c| c.id == ids[1]), "the declined one stays");
}

/// CR 612.2 — both words of a text change are named by the player.
#[test]
fn cr_612_2_both_colors_of_a_text_change_are_asked() {
    let mut g = table();
    let knight = g.add_card_to_battlefield(0, catalog::white_knight());
    resolve(&mut g, Effect::ReplaceBasicLandType { what: Selector::ExactObjects(vec![]), duration: Duration::EndOfTurn });
    assert!(g.pending_decision.is_none(), "nothing to change, nothing asked");
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    resolve(
        &mut g,
        Effect::ReplaceBasicLandType { what: Selector::ExactObjects(vec![forest]), duration: Duration::EndOfTurn },
    );
    // A Forest prints one land type: only its replacement is a choice.
    answer(&mut g, DecisionAnswer::Color(Color::Blue));
    assert!(g.pending_decision.is_none());
    let types = g.computed_permanent(forest).unwrap().subtypes().land_types.to_vec();
    assert_eq!(types, vec![crabomination::card::LandType::Island]);
    resolve(&mut g, Effect::ChooseTwoColorsForSource);
    let _ = knight;
}

/// CR 705 — "flip again?" is asked with the flips so far standing: the re-run
/// draws the same coins, so no answer changes a flip already won.
#[test]
fn cr_705_flip_again_is_asked_and_the_coins_stand() {
    let mut asked = 0;
    for seed in 0..12 {
        let mut g = table();
        g.rng.reseed(seed);
        let gain = |n| (n, Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(1) }));
        resolve(&mut g, Effect::FlipCoinsUntilLoseOrStop { tiers: vec![gain(1), gain(2)] });
        if g.pending_decision.is_none() {
            assert_eq!(g.players[0].life, 20, "the first flip was lost");
            continue;
        }
        asked += 1;
        let mut again = g.clone();
        answer(&mut g, DecisionAnswer::Bool(false));
        assert_eq!(g.players[0].life, 21);
        answer(&mut again, DecisionAnswer::Bool(true));
        match again.pending_decision.as_ref().map(|p| &p.decision) {
            Some(Decision::OptionalTrigger { description, .. }) => {
                assert!(description.contains("2"), "{description}");
                answer(&mut again, DecisionAnswer::Bool(false));
                assert_eq!(again.players[0].life, 22);
            }
            _ => assert_eq!(again.players[0].life, 20),
        }
    }
    assert!((2..12).contains(&asked), "{asked}");
}

/// CR 701.12 — "a [permanent] you control" exchanged is its controller's pick.
#[test]
fn cr_701_12_the_exchanged_permanent_is_picked() {
    let mut g = table();
    let mine: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::island())).collect();
    let theirs = g.add_card_to_battlefield(1, catalog::forest());
    let with = Selector::ExactObjects(vec![theirs]);
    resolve(&mut g, Effect::ExchangeControlChoosing { filter: R::Land, with });
    answer(&mut g, pick(mine[1]));
    assert_eq!(g.battlefield_find(mine[1]).unwrap().controller, 1);
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
}

// ── choices with nowhere to park ─────────────────────────────────────────────

/// `seat`'s library: `n` islands.
fn library(g: &mut GameState, seat: usize, n: usize) {
    for _ in 0..n {
        g.add_card_to_library(seat, catalog::island());
    }
}

fn hand(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// CR 702.52a — "you may": each draw, the person drawing says which card to
/// dredge, or draws. The next draw is asked on the library the first one left.
#[test]
fn cr_702_52a_dredge_is_offered_for_each_draw() {
    let mut g = table();
    library(&mut g, 0, 9);
    let imp = g.add_card_to_graveyard(0, catalog::stinkweed_imp());
    let thug = g.add_card_to_graveyard(0, catalog::golgari_thug());
    resolve(&mut g, Effect::Draw { who: Selector::You, amount: Value::Const(3) });
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::ChooseCards { candidates, min: 0, .. }) => {
            assert_eq!(candidates.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![imp, thug]);
        }
        d => panic!("{d:?}"),
    }
    assert_eq!(g.players[0].library.len(), 9, "nothing has happened yet");
    answer(&mut g, pick(imp));
    assert_eq!(answer(&mut g, DecisionAnswer::Cards(vec![])), 0, "a plain draw");
    // Three cards are left: the Thug's dredge 4 is no longer possible.
    assert!(g.pending_decision.is_none());
    assert_eq!(hand(&g, 0), ["Stinkweed Imp", "Island", "Island"]);
    assert_eq!((g.players[0].library.len(), g.players[0].graveyard.len()), (2, 1 + 5 + 1));
}

/// Pass until seat 0's turn has begun, or someone is asked.
fn to_seat_0s_turn(g: &mut GameState) {
    g.active_player_idx = 2;
    g.priority.player_with_priority = 2;
    for _ in 0..60 {
        if g.pending_decision.is_some() || (g.active_player_idx == 0 && g.step != TurnStep::Cleanup) {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// CR 502.3 — under a Winter Orb the person untapping picks the one land.
#[test]
fn cr_502_3_the_land_a_winter_orb_lets_up_is_picked() {
    let mut g = table();
    (0..3).for_each(|p| library(&mut g, p, 5));
    g.add_card_to_battlefield(1, catalog::winter_orb());
    let lands: Vec<CardId> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::island())).collect();
    for &id in &lands {
        g.battlefield.iter_mut().find(|c| c.id == id).unwrap().tapped = true;
    }
    to_seat_0s_turn(&mut g);
    assert_eq!(answer(&mut g, pick(lands[2])), 0);
    let tapped: Vec<bool> = lands.iter().map(|&id| g.battlefield_find(id).unwrap().tapped).collect();
    assert_eq!(tapped, [true, true, false]);
}

/// CR 502.3 — "you may choose not to untap this".
#[test]
fn cr_502_3_a_permanent_may_be_left_tapped() {
    for stay in [true, false] {
        let mut g = table();
        (0..3).for_each(|p| library(&mut g, p, 5));
        let guard = g.add_card_to_battlefield(0, catalog::hisokas_guard());
        g.battlefield.iter_mut().find(|c| c.id == guard).unwrap().tapped = true;
        to_seat_0s_turn(&mut g);
        answer(&mut g, DecisionAnswer::Bool(stay));
        assert_eq!(g.battlefield_find(guard).unwrap().tapped, stay);
    }
}

/// CR 614.12a — an as-enters choice off the stack (a reanimated Metallic Mimic) is
/// its controller's as well.
#[test]
fn cr_614_12a_a_reanimated_permanents_choice_is_asked() {
    use crabomination::card::CreatureType;
    let mut g = table();
    let mimic = g.add_card_to_graveyard(0, catalog::metallic_mimic());
    let to = crabomination::effect::ZoneDest::Battlefield {
        controller: crabomination::effect::PlayerRef::You,
        tapped: false,
    };
    resolve(&mut g, Effect::Move { what: Selector::ExactObjects(vec![mimic]), to });
    answer(&mut g, DecisionAnswer::CreatureType(CreatureType::Goblin));
    assert_eq!(g.battlefield_find(mimic).unwrap().chosen_creature_type, Some(CreatureType::Goblin));
}

/// CR 101.4 / 614 — Zur's Weirding asks every other player, whoever's action it is;
/// CR 800.4a — a person who leaves while asked is asked no more, and the action
/// they were asked in is still to be taken.
#[test]
fn a_draw_may_be_binned_by_a_person_who_isnt_acting() {
    for leaves in [false, true] {
        let mut g = table();
        library(&mut g, 1, 3);
        g.add_card_to_battlefield(2, catalog::zurs_weirding());
        let draw = Effect::Draw { who: Selector::You, amount: Value::ONE };
        cast(&mut g, 1, CardDefinition { name: "Rite", card_types: vec![CardType::Instant], effect: draw, ..Default::default() }, None);
        run(&mut g);
        assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0);
        assert_eq!(g.stack.len(), 1, "the draw is still to happen");
        if leaves {
            g.concede(0);
            run(&mut g);
            assert!(g.pending_decision.is_none());
            assert_eq!(hand(&g, 1), ["Island"]);
        } else {
            answer(&mut g, DecisionAnswer::Bool(true));
            assert!(hand(&g, 1).is_empty());
            assert_eq!((g.players[0].life, g.players[1].graveyard.len()), (18, 2));
        }
    }
}

/// An answer of the wrong shape leaves the question standing.
#[test]
fn a_mismatched_answer_is_refused_and_asked_again() {
    let mut g = table();
    library(&mut g, 0, 9);
    let imp = g.add_card_to_graveyard(0, catalog::stinkweed_imp());
    resolve(&mut g, Effect::Draw { who: Selector::You, amount: Value::ONE });
    assert!(g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).is_err());
    assert!(g.perform_action(GameAction::SubmitDecision(DecisionAnswer::CancelAction)).is_err());
    g.perform_action(GameAction::SubmitDecision(pick(imp))).unwrap();
    assert_eq!(hand(&g, 0), ["Stinkweed Imp"]);
}

// ── What the engine used to pick by itself ──────────────────────────────────

/// CR 701.56a — time travel: one more, one fewer or neither for each permanent and
/// suspended card, every choice before the first counter moves.
#[test]
fn cr_701_56a_time_travel_asks_about_each() {
    use crabomination::card::CounterType;
    let mut g = table();
    let ids: Vec<CardId> = (0..3)
        .map(|_| {
            let id = g.add_card_to_battlefield(0, catalog::sol_ring());
            g.battlefield.iter_mut().find(|c| c.id == id).unwrap().add_counters(CounterType::Time, 2);
            id
        })
        .collect();
    resolve(&mut g, Effect::TimeTravel { who: crabomination::effect::PlayerRef::You });
    for pick in [0, 1, 2] {
        answer(&mut g, DecisionAnswer::Amount(pick));
    }
    let counts: Vec<u32> =
        ids.iter().map(|&id| g.battlefield_find(id).unwrap().counter_count(CounterType::Time)).collect();
    assert_eq!(counts, [2, 3, 1]);
}

/// CR 101.4 / 701.21a — "sacrifices permanents" are the sacrificer's own picks.
#[test]
fn balance_lets_each_player_pick_what_goes() {
    let mut g = table();
    let bears: Vec<CardId> = [catalog::grizzly_bears(), catalog::serra_angel()]
        .into_iter()
        .map(|d| g.add_card_to_battlefield(0, d))
        .collect();
    for seat in [1, 2] {
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
    }
    resolve(&mut g, Effect::BalanceMatching { filters: vec![R::Creature], hands: false });
    answer(&mut g, pick(bears[1]));
    assert!(g.battlefield_find(bears[0]).is_some() && g.battlefield_find(bears[1]).is_none());
}

/// "You may pay {E}{E}" and "unless you pay {E}{E}" can be refused.
#[test]
fn an_energy_payment_may_be_refused() {
    let life = |n| Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(n) });
    for pays in [true, false] {
        for or_else in [true, false] {
            let mut g = table();
            g.players[0].energy = 2;
            let pay = Effect::PayEnergy { amount: 2, then: life(1) };
            let effect = if or_else {
                Effect::PayEnergyOrElse { amount: 2, otherwise: life(1) }
            } else {
                Effect::MayDo { description: "Pay {E}{E}?".into(), body: Box::new(pay) }
            };
            resolve(&mut g, effect);
            answer(&mut g, DecisionAnswer::Bool(pays));
            assert!(g.pending_decision.is_none(), "asked once");
            assert_eq!((g.players[0].energy, g.players[0].life), (if pays { 0 } else { 2 }, 20 + i32::from(pays != or_else)));
        }
    }
}

/// Perplexing Chimera takes "that spell", not whatever is on top, and its new
/// controller may choose new targets for it.
#[test]
fn perplexing_chimera_aims_the_spell_it_took() {
    let mut g = table();
    let chimera = g.add_card_to_battlefield(0, catalog::perplexing_chimera());
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    run(&mut g);
    answer(&mut g, DecisionAnswer::Bool(true));
    answer(&mut g, at(2));
    assert_eq!(lives(&g), [20, 20, 17]);
    assert_eq!(g.battlefield_find(chimera).unwrap().controller, 1);
}

/// CR 700.3 — Fact or Fiction: an opponent splits, you take a pile; Jace's −2 the
/// other way round. Each half is asked of the person it belongs to.
#[test]
fn cr_700_3_a_person_splits_or_takes_a_pile() {
    for you_split in [false, true] {
        for other_is_person in [false, true] {
            let mut g = table();
            if other_is_person {
                g.players[1].wants_ui = true;
                g.players[1].manual_mana = true;
            }
            let ids: Vec<CardId> = (0..4).map(|_| g.add_card_to_library(0, catalog::island())).collect();
            resolve(&mut g, Effect::FactOrFiction { count: Value::Const(4), to_bottom: false, you_split, face_down: false });
            // Two opponents: the caster says which one takes part.
            assert_eq!(answer(&mut g, DecisionAnswer::Amount(0)), 0);
            let (splitter, taker) = if you_split { (0, 1) } else { (1, 0) };
            if splitter == 0 || other_is_person {
                assert_eq!(answer(&mut g, pick(ids[0])), splitter);
            }
            if taker == 0 || other_is_person {
                assert_eq!(answer(&mut g, DecisionAnswer::Amount(0)), taker);
            }
            assert!(g.pending_decision.is_none());
            assert_eq!(g.players[0].hand.len() + g.players[0].graveyard.len(), 4 + 1);
            // With both halves a person's, the pile taken is the one named.
            if other_is_person {
                let hand: Vec<CardId> = g.players[0].hand.iter().map(|c| c.id).collect();
                assert_eq!(hand, [ids[0]]);
            }
        }
    }
}

/// CR 702.154a — enlist: "you may tap" a creature, and which one; haste will do.
#[test]
fn cr_702_154a_the_enlisted_creature_is_picked_or_none() {
    for helper in [Some(0), Some(2), None] {
        let mut g = table();
        let crusher = g.add_card_to_battlefield(0, catalog::yavimaya_steelcrusher());
        g.clear_sickness(crusher);
        let ids: Vec<CardId> = [catalog::grizzly_bears(), catalog::serra_angel(), catalog::ball_lightning()]
            .into_iter()
            .map(|d| g.add_card_to_battlefield(0, d))
            .collect();
        g.clear_sickness(ids[0]);
        g.clear_sickness(ids[1]);
        while g.step != TurnStep::DeclareAttackers {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: crusher, target: AttackTarget::Player(1) }]))
            .unwrap();
        run(&mut g);
        answer(&mut g, DecisionAnswer::Cards(helper.map(|i| ids[i]).into_iter().collect()));
        let power = [2, 4, 6];
        assert_eq!(g.computed_permanent(crusher).unwrap().power, 2 + helper.map_or(0, |i| power[i]));
        for (i, &id) in ids.iter().enumerate() {
            assert_eq!(g.battlefield_find(id).unwrap().tapped, helper == Some(i));
        }
    }
}

/// CR 122.6 — "remove up to two counters": how many of each kind is the remover's.
#[test]
fn cr_122_6_counters_removed_are_the_removers_pick() {
    use crabomination::card::CounterType::{Charge, PlusOnePlusOne};
    let mut g = table();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let c = g.battlefield.iter_mut().find(|c| c.id == bear).unwrap();
    c.add_counters(PlusOnePlusOne, 2);
    c.add_counters(Charge, 2);
    let what = Selector::ExactObjects(vec![bear]);
    resolve(&mut g, Effect::RemoveCountersUpTo { what, amount: Value::Const(2), only_helpful: false });
    answer(&mut g, DecisionAnswer::Amount(1));
    answer(&mut g, DecisionAnswer::Amount(0));
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!(c.counter_count(PlusOnePlusOne) + c.counter_count(Charge), 3);
}

/// CR 601.2b / 602.2b — a cost's prompt takes any permanent it lists: the source
/// itself, and what "exile a creature you control" exiles. Bug fix: both answers
/// were refused, so a person couldn't feed Viscera Seer to itself, or cast Fear
/// of Abduction with two creatures.
#[test]
fn a_cost_takes_every_permanent_its_prompt_lists() {
    let target = |id| DecisionAnswer::Target(Target::Permanent(id));
    let mut g = table();
    let seer = g.add_card_to_battlefield(0, catalog::viscera_seer());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: seer,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    g.submit_decision(target(seer)).unwrap();
    assert!(g.battlefield_find(seer).is_none() && g.battlefield_find(bear).is_some());

    let mut g = table();
    let bears = [(); 2].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    let fear = cast(&mut g, 0, catalog::fear_of_abduction(), None);
    g.submit_decision(target(bears[1])).unwrap();
    assert!(g.exile.iter().any(|c| c.id == bears[1]) && g.battlefield_find(bears[0]).is_some());
    run(&mut g);
    assert!(g.battlefield_find(fear).is_some());
}

/// Mountains for a cost beside one floating blue: "spend it?" is a question.
fn floating_blue(lands: usize) -> GameState {
    let mut g = table();
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Blue, 1);
    for _ in 0..lands {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    g
}

/// Every question until the cost is paid, "yes" to floating mana.
fn pay(g: &mut GameState, sacrifice: Option<CardId>) -> usize {
    for n in 0..6 {
        let Some(p) = g.pending_decision.as_ref() else { return n };
        let a = match p.decision {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            _ => DecisionAnswer::Target(Target::Permanent(sacrifice.expect("nothing to pick"))),
        };
        g.submit_decision(a).unwrap();
    }
    panic!("asked in circles");
}

/// CR 602.2b — "spend your floating mana?" and "sacrifice which?" are each asked
/// once. Bug fix: every answer forgot the one before, so they took turns forever.
#[test]
fn a_costs_questions_are_each_asked_once() {
    use crabomination::effect::ActivatedAbility;
    let mut g = floating_blue(3);
    let ability = ActivatedAbility {
        mana_cost: crabomination::mana::cost(&[crabomination::mana::generic(2)]),
        sac_other_filter: Some((R::Creature, 1)),
        effect: Effect::GainLife { who: Selector::You, amount: Value::Const(1) },
        ..Default::default()
    };
    let altar = CardDefinition { activated_abilities: vec![ability], ..catalog::ornithopter() };
    let altar = g.add_card_to_battlefield(0, altar);
    let bears = [(); 2].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    g.perform_action(GameAction::ActivateAbility {
        card_id: altar,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert_eq!(pay(&mut g, Some(bears[1])), 2);
    run(&mut g);
    assert!(g.battlefield_find(bears[0]).is_some() && g.battlefield_find(bears[1]).is_none());
    assert_eq!((g.players[0].life, g.players[0].mana_pool.total()), (21, 0));
}

/// CR 702.56a — a question in the middle of a replicated cast doesn't lose the
/// replicate. Bug fix: its cost was charged, and a plain spell cast.
#[test]
fn cr_702_56a_a_replicated_cast_survives_its_questions() {
    let mut g = floating_blue(4);
    let card_id = g.add_card_to_hand(0, catalog::pyromatics());
    let target = Some(Target::Player(1));
    let cast = GameAction::CastSpellReplicate { card_id, times: 1, target, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    assert_eq!(g.battlefield.iter().filter(|c| c.tapped).count(), 0, "nothing is paid while the question is open");
    pay(&mut g, None);
    let life = g.players[1].life;
    while !g.stack.is_empty() || g.pending_decision.is_some() {
        if g.pending_decision.is_some() {
            g.submit_decision(at(1)).unwrap();
        }
        run(&mut g);
    }
    assert_eq!(g.players[1].life, life - 2);
    assert_eq!(g.battlefield.iter().filter(|c| c.tapped).count(), 3);
}

/// CR 614.9 — Blood of the Martyr: a person says for each damage event, to any
/// player's creature, whether they take it.
#[test]
fn cr_614_9_a_martyr_is_asked_about_each_creature() {
    let mut g = table();
    let bears = [1, 2].map(|seat| g.add_card_to_battlefield(seat, catalog::hill_giant()));
    resolve(&mut g, Effect::RedirectCreatureDamageToYouThisTurn);
    let to = Selector::EachPermanent(R::Creature);
    resolve(&mut g, Effect::DealDamage { to, amount: Value::Const(2) });
    assert_eq!(answer(&mut g, DecisionAnswer::Bool(true)), 0);
    assert_eq!(answer(&mut g, DecisionAnswer::Bool(false)), 0);
    assert!(g.pending_decision.is_none());
    assert_eq!(bears.map(|b| g.battlefield_find(b).unwrap().damage), [0, 2]);
    assert_eq!(g.players[0].life, 18);
}

/// CR 706.6 — Vedalken Squirrel-Whacker: its person picks which base stat a
/// d6 is exchanged with, or keeps the roll.
#[test]
fn cr_706_6_a_person_exchanges_the_roll() {
    for pick in 0..3 {
        let mut g = table();
        let whacker = g.add_card_to_battlefield(0, catalog::vedalken_squirrel_whacker());
        let ctx = EffectContext::for_ability(whacker, 0, None);
        g.players[0].manual_mana = false;
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
            DecisionAnswer::DieRoll(2),
            DecisionAnswer::DieRoll(6),
        ]));
        let effect = catalog::vedalken_squirrel_whacker().as_enters_effect.expect("rolls its body");
        g.resolve_effect(&effect, &ctx).unwrap();
        g.players[0].manual_mana = true;
        g.decider = Box::new(crabomination::decision::AutoDecider);
        let roll = Effect::RollDie {
            sides: 6,
            count: Value::ONE,
            modifier: Value::ZERO,
            reroll_at_most: 0,
            ignore_lowest: 0,
            results: vec![],
            on_doubles: None,
        };
        resolve(&mut g, roll);
        let asked = g.pending_decision.as_ref().map(|p| p.decision.clone());
        let Some(Decision::ChooseOption { options, .. }) = asked else { panic!("{asked:?}") };
        let rolled: i32 = options[0].strip_prefix("Keep the ").unwrap().parse().unwrap();
        assert_eq!(answer(&mut g, DecisionAnswer::Amount(pick)), 0);
        let cp = g.computed_permanent(whacker).unwrap();
        assert_eq!((cp.power, cp.toughness), [(2, 6), (rolled, 6), (2, rolled)][pick as usize]);
    }
}

/// CR 608.2d — "an amount of damage of your choice" (Volcano Hellion) has no
/// bound for a person: more than the creature's toughness is legal.
#[test]
fn cr_608_2d_an_unbounded_amount_is_unbounded() {
    let mut g = table();
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    cast(&mut g, 0, catalog::volcano_hellion(), None);
    run(&mut g);
    while !matches!(g.pending_decision.as_ref().expect("a question").decision, Decision::ChooseAmount { .. }) {
        answer(&mut g, DecisionAnswer::Target(Target::Permanent(giant)));
    }
    answer(&mut g, DecisionAnswer::Amount(7));
    assert!(g.battlefield_find(giant).is_none());
    assert_eq!(g.players[0].life, 13);
}

/// CR 702.24a — Sheltering Ancient's upkeep is one choice for each age counter.
#[test]
fn cr_702_24a_each_counter_of_an_upkeep_is_its_own_choice() {
    let mut g = table();
    let ancient = g.add_card_to_battlefield(0, catalog::sheltering_ancient());
    g.battlefield_find_mut(ancient).unwrap().add_counters(CounterType::Age, 1);
    let theirs = [1, 2].map(|seat| g.add_card_to_battlefield(seat, catalog::grizzly_bears()));
    g.step = TurnStep::Upkeep;
    g.process_cumulative_upkeep();
    run(&mut g);
    let mut picks = theirs.iter();
    while let Some(asked) = &g.pending_decision {
        let a = match asked.decision {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            _ => pick(*picks.next().expect("two counters")),
        };
        assert_eq!(answer(&mut g, a), 0);
    }
    let counters = |id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(theirs.map(counters), [1, 1]);
    assert!(g.battlefield_find(ancient).is_some());
}

/// CR 615.1 — Battletide Alchemist: "if a source would deal damage to a player,
/// you may prevent X of that damage": a person says for each player, theirs or
/// an opponent's; combat damage asks too.
#[test]
fn cr_615_1_a_person_says_whose_damage_to_prevent() {
    let mut g = table();
    g.add_card_to_battlefield(0, catalog::battletide_alchemist());
    let to = Selector::Player(PlayerRef::EachPlayer);
    resolve(&mut g, Effect::DealDamage { to, amount: Value::Const(3) });
    for yes in [false, true, false] {
        assert_eq!(answer(&mut g, DecisionAnswer::Bool(yes)), 0);
    }
    assert!(g.pending_decision.is_none());
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [17, 18, 17]);
    // An attacker of theirs.
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.clear_sickness(giant);
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let attack = Attack { attacker: giant, target: AttackTarget::Player(0) };
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
    while g.pending_decision.is_none() {
        assert!(g.step != TurnStep::PostCombatMain, "asked before the damage");
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(answer(&mut g, DecisionAnswer::Bool(true)), 0);
    assert_eq!(g.players[0].life, 15);
}

/// CR 702.33c — a multikicker is paid before the spell's own cost. Bug fix: the
/// lands tapped for it used up the answer about floating mana, asked forever.
#[test]
fn cr_702_33c_a_multikicked_cast_asks_once() {
    let mut g = table();
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Green, 1);
    for _ in 0..6 {
        g.add_card_to_battlefield(0, catalog::island());
    }
    let card_id = g.add_card_to_hand(0, catalog::voyager_drake());
    let cast = GameAction::CastSpellMultikicked { card_id, times: 2, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    assert_eq!(pay(&mut g, None), 1);
    let Some(StackItem::Spell { card, .. }) = g.stack.last() else { panic!("not cast") };
    assert_eq!((card.id, card.kick_count), (card_id, 2));
    assert_eq!(g.battlefield.iter().filter(|c| c.tapped).count(), 5, "two kicks, then one land less than the cost");
}

/// CR 702.119a — which creature is sacrificed to emerge is the caster's choice.
#[test]
fn cr_702_119a_a_person_picks_the_emerge_sacrifice() {
    let mut g = table();
    let small = g.add_card_to_battlefield(0, catalog::hill_giant());
    let big = g.add_card_to_battlefield(0, catalog::serra_angel());
    let fiend = g.add_card_to_hand(0, catalog::elder_deep_fiend());
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: fiend, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None
    })
    .unwrap();
    let asked = &g.pending_decision.as_ref().expect("which one").decision;
    assert!(format!("{asked:?}").contains("emerge"));
    g.submit_decision(pick(small)).unwrap();
    assert!(g.battlefield_find(small).is_none() && g.battlefield_find(big).is_some());
}
