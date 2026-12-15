//! The hundred-fourteenth Commander run: CR 601.2c — every player cast path
//! asks for a required target. The hand and flashback casts rejected a cast
//! announcing no target; adventure, split, aftermath, retrace, escape (and the
//! foretell, plot, omen, harmonize, command-zone and alt-cost paths) put the
//! spell on the stack targetless, to resolve for nobody.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

type Act = fn(CardId, Option<Target>, Vec<CardId>) -> GameAction;
type Case = (&'static str, fn() -> crabomination::card::CardDefinition, Zone, Act);

/// CR 601.2c — a targetless cast of a required-target face is refused with
/// `TargetRequired` and leaves the card where it was; naming the target casts.
#[test]
fn cr_601_2c_every_alternate_cast_path_needs_its_required_target() {
    let cases: [Case; 5] = [
        ("Stomp (adventure)", catalog::bonecrusher_giant, Zone::Hand, |card_id, target, _| GameAction::CastAdventure {
            card_id, target, additional_targets: vec![], mode: None, x_value: None,
        }),
        ("Ice (split half)", catalog::fire_ice, Zone::Hand, |card_id, target, _| GameAction::CastSplitRight {
            card_id, target, additional_targets: vec![], mode: None, x_value: None,
        }),
        ("Victory (aftermath)", catalog::onward_victory, Zone::Graveyard, |card_id, target, _| GameAction::CastAftermath {
            card_id, target, additional_targets: vec![], mode: None, x_value: None,
        }),
        ("Flame Jab (retrace)", catalog::flame_jab, Zone::Graveyard, |card_id, target, _| GameAction::CastRetrace {
            card_id, target, additional_targets: vec![], mode: None, x_value: None,
        }),
        ("Fruit of Tizerus (escape)", catalog::fruit_of_tizerus, Zone::Graveyard, |card_id, target, mut exile_cards| {
            exile_cards.truncate(3);
            // "Target player" — the opponent, not the bears.
            let target = target.map(|_| Target::Player(1));
            GameAction::CastEscape { card_id, exile_cards, target, additional_targets: vec![], mode: None, x_value: None }
        }),
    ];
    for (name, def, zone, act) in cases {
        let mut g = two_player_game();
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let card = match zone {
            Zone::Hand => g.add_card_to_hand(0, def()),
            _ => g.add_card_to_graveyard(0, def()),
        };
        g.add_card_to_hand(0, catalog::mountain());
        let fodder: Vec<CardId> = (0..5).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
        for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
            g.players[0].mana_pool.add(c, 5);
        }
        g.players[0].mana_pool.add_colorless(5);
        let err = g.perform_action(act(card, None, fodder.clone()));
        assert!(matches!(err, Err(GameError::TargetRequired)), "{name}: {err:?}");
        let home = match zone {
            Zone::Hand => g.players[0].hand.iter().any(|c| c.id == card),
            _ => g.players[0].graveyard.iter().any(|c| c.id == card),
        };
        assert!(home, "{name}: the card stays put");
        assert!(g.stack.is_empty(), "{name}: nothing was cast");
        g.perform_action(act(card, Some(Target::Permanent(bears)), fodder)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(g.stack.len(), 1, "{name}: naming the target casts");
    }
}

#[derive(Clone, Copy)]
enum Zone {
    Hand,
    Graveyard,
}

/// CR 601.2c / 303.4a — a disturbed Aura (CR 702.146) names its enchant target
/// as it's cast: Brinebound Gift can't aim at a land or a hexproof opponent's
/// creature (the disturb path checked no target at all), only a creature.
#[test]
fn cr_601_2c_a_disturbed_aura_checks_its_enchant_target() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let bogle = g.add_card_to_battlefield(1, catalog::slippery_bogle());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let comber = g.add_card_to_graveyard(0, catalog::brine_comber());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let disturb = |t| GameAction::CastDisturb { card_id: comber, target: Some(Target::Permanent(t)), additional_targets: vec![] };
    assert!(g.perform_action(disturb(land)).is_err(), "enchant creature");
    assert!(g.perform_action(disturb(bogle)).is_err(), "hexproof");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == comber) && g.stack.is_empty());
    g.perform_action(disturb(bear)).expect("a creature");
    assert_eq!(g.stack.len(), 1);
}

/// CR 601.2c — a cast off a may-play grant (impulse draw: `CastFromZoneWithoutPaying`)
/// announcing no target for Lightning Bolt is refused before anything is paid.
#[test]
fn cr_601_2c_a_granted_cast_needs_its_required_target() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_exile(0, catalog::lightning_bolt());
    let turn = g.turn_number;
    g.exile.iter_mut().find(|c| c.id == bolt).unwrap().may_play_until = Some(crabomination::card::MayPlayPermission {
        player: 0,
        granted_turn: turn,
        duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
        exile_after: false,
        miracle: false,
        pay_life: false,
        cast_only: false,
        locks_further_casts: false,
        one_cast_group: None,
        bottom_after: false,
        undaunted: false,
        affinity_for_artifacts: false,
        enters_tapped: false,
    });
    g.players[0].mana_pool.add(Color::Red, 1);
    let cast = |target| GameAction::CastFromZoneWithoutPaying {
        card_id: bolt, target, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(matches!(g.perform_action(cast(None)), Err(GameError::TargetRequired)));
    assert!(g.exile.iter().any(|c| c.id == bolt) && g.players[0].mana_pool.total() == 1, "nothing moved or paid");
    g.perform_action(cast(Some(Target::Player(1)))).expect("aimed at a player");
    assert_eq!(g.stack.len(), 1);
}

/// CR 303.4a + 601.2c — an Aura spell requires a target: Pacifism cast with
/// none announced is refused (it used to resolve unattached and die to CR
/// 704.5m); naming the creature casts it.
#[test]
fn cr_303_4a_an_aura_spell_needs_its_target() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let pacifism = g.add_card_to_hand(0, catalog::pacifism());
    g.players[0].mana_pool.add(Color::White, 2);
    let cast = |target| GameAction::CastSpell { card_id: pacifism, target, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast(None)).is_err());
    assert!(g.players[0].hand.iter().any(|c| c.id == pacifism) && g.stack.is_empty());
    g.perform_action(cast(Some(Target::Permanent(bear)))).expect("aimed at the bear");
    assert_eq!(g.stack.len(), 1);
}

/// CR 118.3 — a payer that answered "pay" to a "discard a card or lose 3 life"
/// tax (The Death of Gwen Stacy's chapter II) then picks *which* card: a cost
/// already agreed to, so the pick is exactly one. It was "up to one", and the
/// bot's cost picker sheds only the minimum — two seats at 3 and 2 life took
/// the 3 and a 3-seat pod drew (audit sweep 31596, seed 3163296).
#[test]
fn cr_118_3_an_agreed_discard_tax_picks_its_card() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.players[1].wants_ui = true;
    g.players[1].life = 3;
    let keep = g.add_card_to_hand(1, catalog::island());
    g.add_card_to_hand(1, catalog::counterspell());
    let saga = g.add_card_to_battlefield(0, catalog::the_death_of_gwen_stacy());
    g.battlefield_find_mut(saga).unwrap().add_counters(crabomination::card::CounterType::Lore, 1);
    let lore = crabomination::effect::Effect::AddCounter {
        what: crabomination::effect::Selector::ExactObjects(vec![saga]),
        kind: crabomination::card::CounterType::Lore,
        amount: crabomination::effect::Value::ONE,
    };
    let evs = g.resolve_effect(&lore, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("chapter II");
    }
    g.submit_decision(DecisionAnswer::Bool(true)).expect("seat 1 pays");
    let Some(Decision::ChooseCards { min, max, candidates, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone())
    else {
        panic!("seat 1 picks the card: {:?}", g.pending_decision.as_ref().map(|p| &p.decision));
    };
    assert_eq!((min, max), (1, 1), "the agreed discard is one card, not up to one");
    assert_eq!(candidates.len(), 2);
    g.submit_decision(DecisionAnswer::Cards(vec![keep])).expect("discard it");
    assert_eq!(g.players[1].life, 3, "paid, not 3 life");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == keep));
}

/// CR 702.21b — a ward paid by picking asks "pay it?" first, then exactly which
/// card: Murder at Scavenger Regent (Ward—Discard a card). The pick alone was
/// the consent ("choose fewer to let it be countered"), and a bot seat's cost
/// picker sheds only the minimum, so every pod spell at it was countered.
#[test]
fn cr_702_21b_a_discard_ward_asks_consent_then_the_card() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].wants_ui = true;
    let regent = g.add_card_to_battlefield(1, catalog::scavenger_regent());
    let murder = g.add_card_to_hand(0, catalog::murder());
    let shed = g.add_card_to_hand(0, catalog::island());
    g.add_card_to_hand(0, catalog::island());
    g.players[0].mana_pool.add(Color::Black, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: murder, target: Some(Target::Permanent(regent)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("murder");
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("ward");
    }
    assert!(
        matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::OptionalTrigger { .. })),
        "pay it? first: {:?}",
        g.pending_decision.as_ref().map(|p| &p.decision),
    );
    g.submit_decision(DecisionAnswer::Bool(true)).expect("pay");
    let Some(Decision::ChooseCards { min, max, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else {
        panic!("then which card");
    };
    assert_eq!((min, max), (1, 1));
    g.submit_decision(DecisionAnswer::Cards(vec![shed])).expect("discard it");
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("murder resolves");
    }
    assert!(g.battlefield_find(regent).is_none(), "paid: Murder resolved");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == shed));
}
