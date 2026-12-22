//! CR 608.2d — a choice made as an effect resolves is the named player's: a
//! prompting seat makes it, not the engine's default (`game/effects/choices.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{CounteredSpellZone, Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// Three seats, all at a UI; seat 0 is about to act.
fn table() -> GameState {
    let mut g = multi_player_game(3);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for p in &mut g.players {
        p.wants_ui = true;
    }
    g
}

/// Seat 0 casts a free sorcery reading `effect`, up to its first question.
fn resolve(g: &mut GameState, effect: Effect) {
    let def = CardDefinition { name: "Test Rite", card_types: vec![CardType::Sorcery], effect, ..Default::default() };
    let card_id = g.add_card_to_hand(0, def);
    let cast = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("the rite");
    drain_stack(g);
}

/// The seat asked, answering `a`.
fn answer(g: &mut GameState, a: DecisionAnswer) -> usize {
    let seat = g.pending_decision.as_ref().expect("a question").acting_player();
    g.submit_decision(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    seat
}

fn pick(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Cards(vec![id])
}

/// `defs` on top of seat 0's library, first on top.
fn stack_library(g: &mut GameState, defs: Vec<CardDefinition>) -> Vec<CardId> {
    let ids: Vec<CardId> = defs.into_iter().map(|d| g.add_card_to_hand(0, d)).collect();
    for id in ids.iter().rev() {
        let card = g.players[0].remove_from_hand(*id).unwrap();
        g.players[0].library.insert(0, card);
    }
    ids
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

/// CR 701.62a — manifest dread: the player picks which of the two to manifest.
#[test]
fn cr_701_62a_the_manifester_picks_the_card() {
    let mut g = table();
    let top = stack_library(&mut g, vec![catalog::island(), catalog::serra_angel()]);
    resolve(&mut g, Effect::ManifestDread { who: PlayerRef::You });
    assert_eq!(answer(&mut g, pick(top[1])), 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(top[1]).is_some_and(|c| c.face_down));
    assert!(in_graveyard(&g, 0, top[0]));
}

/// "Mill four cards. You may put a creature card from among them into your
/// hand": milled once, then their pick — or none, and what follows still runs.
#[test]
fn a_milled_card_is_the_players_pick() {
    for take in [true, false] {
        let mut g = table();
        let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::island(), catalog::island()]);
        g.add_card_to_library(0, catalog::island());
        let salvage = Effect::MillThenToHand { amount: Value::Const(4), filter: R::Creature, otherwise: None, optional: true };
        let gain = Effect::GainLife { who: Selector::You, amount: Value::ONE };
        resolve(&mut g, Effect::seq(vec![salvage, gain]));
        answer(&mut g, if take { pick(top[1]) } else { DecisionAnswer::Cards(vec![]) });
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == top[1]), take);
        assert!(in_graveyard(&g, 0, top[0]));
        assert_eq!((g.players[0].library.len(), g.players[0].life), (1, 21));
    }
}

/// The "up to N" form, and its "if you don't" half.
#[test]
fn milled_cards_up_to_n_and_the_otherwise() {
    for n in [2, 0] {
        let mut g = table();
        let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::llanowar_elves()]);
        let effect = Effect::MillThenToHandN {
            amount: Value::Const(3),
            filter: R::Creature,
            take: Value::Const(2),
            otherwise: Some(Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(3) })),
        };
        resolve(&mut g, effect);
        answer(&mut g, DecisionAnswer::Cards(top[1..1 + n].to_vec()));
        drain_stack(&mut g);
        assert_eq!((g.players[0].hand.len(), g.players[0].life), (n, if n == 0 { 23 } else { 20 }));
    }
}

/// CR 701.63a — endure: its controller picks the token or the counters.
#[test]
fn cr_701_63a_endure_asks() {
    for token in [true, false] {
        let mut g = table();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        resolve(&mut g, Effect::Endure { target: Selector::ExactObjects(vec![bear]), n: Value::Const(2) });
        answer(&mut g, DecisionAnswer::Bool(token));
        drain_stack(&mut g);
        let counters = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
        assert_eq!((g.battlefield.iter().filter(|c| c.is_token).count(), counters), if token { (1, 0) } else { (0, 2) });
    }
}

/// CR 702.99a — cipher: the caster picks the creature, or none.
#[test]
fn cr_702_99a_cipher_encodes_the_chosen_creature() {
    let mut g = table();
    g.add_card_to_battlefield(0, catalog::serra_angel());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gain = Effect::GainLife { who: Selector::You, amount: Value::ONE };
    resolve(&mut g, Effect::seq(vec![gain, Effect::Cipher]));
    answer(&mut g, pick(bear));
    drain_stack(&mut g);
    let rite = g.exile.iter().find(|c| c.definition.name == "Test Rite").expect("exiled");
    assert_eq!((rite.encoded_on, g.players[0].life), (Some(bear), 21));
}

/// CR 701.6a — "its owner puts it on their choice of the top or bottom": the
/// countered spell's owner, not the counter's controller.
#[test]
fn a_countered_spells_owner_picks_top_or_bottom() {
    for top in [true, false] {
        let mut g = table();
        g.add_card_to_library(0, catalog::island());
        let mut bolt = catalog::lightning_bolt();
        bolt.cost = Default::default();
        let bolt = g.add_card_to_hand(0, bolt);
        let to = |card_id, t| GameAction::CastSpell { card_id, target: Some(t), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(to(bolt, Target::Player(1))).expect("bolt");
        let counter = CardDefinition {
            name: "Test Counter",
            card_types: vec![CardType::Instant],
            effect: Effect::CounterSpellToZone {
                what: crabomination::effect::shortcut::target_filtered(R::IsSpellOnStack),
                zone: CounteredSpellZone::OwnerLibraryTopOrBottom,
            },
            ..Default::default()
        };
        let counter = g.add_card_to_hand(1, counter);
        g.priority.player_with_priority = 1;
        g.perform_action(to(counter, Target::Permanent(bolt))).expect("counter");
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(answer(&mut g, DecisionAnswer::Bool(top)), 0);
        drain_stack(&mut g);
        let lib = &g.players[0].library;
        assert_eq!(if top { lib.first() } else { lib.last() }.map(|c| c.id), Some(bolt));
        assert_eq!(g.players[1].life, 20);
    }
}

/// CR 101.4 / 608.2d — each opponent picks their own, and all are picked before
/// any is exiled.
#[test]
fn cr_101_4_each_opponent_picks_what_they_exile() {
    let mut g = table();
    let boards: Vec<[CardId; 2]> = (1..3)
        .map(|q| [g.add_card_to_battlefield(q, catalog::grizzly_bears()), g.add_card_to_battlefield(q, catalog::serra_angel())])
        .collect();
    resolve(&mut g, Effect::EachOpponentExilesOwnCreature);
    assert_eq!(answer(&mut g, pick(boards[0][1])), 1);
    assert!(g.exile.is_empty(), "not until everyone has chosen");
    assert_eq!(answer(&mut g, pick(boards[1][0])), 2);
    drain_stack(&mut g);
    let gone: Vec<CardId> = boards.iter().flatten().copied().filter(|&c| g.battlefield_find(c).is_none()).collect();
    assert_eq!(gone, vec![boards[0][1], boards[1][0]]);
}

/// The looked-at card and its price are the looker's call (Mohiam); each card of
/// a Moonlight Bargain is bought or binned on its own.
#[test]
fn looked_at_cards_are_bought_one_by_one() {
    let mut g = table();
    let top = stack_library(&mut g, vec![catalog::serra_angel(), catalog::island(), catalog::grizzly_bears()]);
    resolve(&mut g, Effect::LookTopEachPayLifeOrBin { count: Value::Const(3), life: 2 });
    for yes in [true, false, true] {
        assert!(matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::OptionalTrigger { .. })));
        answer(&mut g, DecisionAnswer::Bool(yes));
    }
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[0].hand.len(), in_graveyard(&g, 0, top[1])), (16, 2, true));
}

/// A duel's bot seat keeps the engine's default its nets were trained on; a
/// player tapping their own mana is asked there too.
#[test]
fn a_duels_bot_keeps_the_default() {
    for human in [false, true] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = human;
        stack_library(&mut g, vec![catalog::island(), catalog::serra_angel()]);
        resolve(&mut g, Effect::ManifestDread { who: PlayerRef::You });
        assert_eq!(g.pending_decision.is_some(), human);
    }
}

/// CR 201.4 — "choose a card name" is a player's to answer, at a UI too.
#[test]
fn a_named_card_is_the_casters_to_name() {
    let mut g = table();
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.add_card_to_graveyard(1, catalog::serra_angel());
    let who = PlayerRef::Seat(1);
    let count = 4;
    resolve(&mut g, Effect::NameCardThenExileFromZones { who, count, filter: R::Any, per_hand_card: Box::new(Effect::Noop) });
    answer(&mut g, DecisionAnswer::NamedCard("Grizzly Bears".into()));
    drain_stack(&mut g);
    assert_eq!(g.exile.iter().map(|c| c.id).collect::<Vec<_>>(), vec![bear]);
}
