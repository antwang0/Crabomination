//! The eighty-seventh Commander run: Osteomancer Adept's graveyard-cast forage
//! (CR 601.2a / 701.61a).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Osteomancer Adept's grant used, a Grizzly Bears and `others` Islands in the
/// graveyard, and mana for the Bears.
fn granted(others: usize) -> (GameState, CardId, Vec<CardId>) {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let adept = g.add_card_to_battlefield(0, catalog::osteomancer_adept());
    g.clear_sickness(adept);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let gy: Vec<CardId> = (0..others).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    g.perform_action(GameAction::ActivateAbility {
        card_id: adept,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("grant");
    drain_stack(&mut g);
    g.players[0].mana_pool.add(Color::Green, 2);
    (g, bear, gy)
}

fn cast(g: &mut GameState, id: CardId) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
}

/// CR 601.2a / 701.61a — the spell is on the stack before its costs are paid,
/// so it can't be one of the three cards it forages. Bug fix: the gate counted
/// the creature being cast, and with two other cards and no Food the cast
/// went through with nothing exiled.
#[test]
fn cr_701_61a_osteomancer_cast_cannot_forage_itself() {
    let (mut g, bear, gy) = granted(2);
    assert!(cast(&mut g, bear).is_err(), "only two other cards to forage");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "the Bears stays put");
    assert!(gy.iter().all(|id| g.players[0].graveyard.iter().any(|c| c.id == *id)));
    assert!(g.exile.is_empty());
}

/// CR 701.61a — a prompting caster picks which three cards Osteomancer
/// Adept's forage exiles. Bug fix: it always exiled the first three.
#[test]
fn cr_701_61a_osteomancer_forage_exiles_the_picked_cards() {
    let (mut g, bear, gy) = granted(4);
    g.players[0].manual_mana = true;
    cast(&mut g, bear).expect("suspends for the forage pick");
    assert!(g.pending_decision.is_some(), "asked how to forage");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(gy[1..].to_vec()))).expect("answer");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.counter_count(CounterType::Finality)), Some(1));
    assert!(g.players[0].graveyard.iter().any(|c| c.id == gy[0]), "the unpicked card stays");
    assert!(gy[1..].iter().all(|id| g.exile.iter().any(|c| c.id == *id)), "the three picked cards");
}

/// CR 122.1 — Mutated Cultist's "up to one target permanent or opponent": an
/// opponent's poison and energy counters are removed and count toward the
/// discount. Bug fix: only permanents could be targeted.
#[test]
fn cr_122_1_mutated_cultist_removes_an_opponents_counters() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[1].poison_counters = 2;
    g.players[1].energy = 1;
    let cultist = g.add_card_to_hand(0, catalog::mutated_cultist());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Player(1))]));
    cast(&mut g, cultist).expect("cast");
    drain_stack(&mut g);
    assert_eq!((g.players[1].poison_counters, g.players[1].energy), (0, 0), "every counter removed");
    // Three counters: Mind Stone ({2}) is free.
    let stone = g.add_card_to_hand(0, catalog::mind_stone());
    cast(&mut g, stone).expect("free after a 3-counter discount");
}

/// CR 122.1 — Etched Slith's "remove a counter from another target permanent
/// or opponent" takes an opponent's energy, not their poison. Bug fix: the
/// player branch removed poison only, and the auto-target never picked an
/// opponent.
#[test]
fn cr_122_1_etched_slith_takes_an_opponents_energy() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let slith = g.add_card_to_battlefield(0, catalog::etched_slith());
    g.players[1].energy = 2;
    g.players[1].poison_counters = 4;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.clear_sickness(slith);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: slith, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!((g.players[1].energy, g.players[1].poison_counters), (1, 4), "one energy, no poison");
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

/// CR 701.34a — a proliferated player gets one more of *each* kind they have,
/// and the pick reads sides: an opponent's poison and rad grow (their energy
/// with them), a teammate's poison doesn't (CR 102.3). Bug fix: proliferate
/// added poison to every other seat — teammates too — never rad, and an
/// opponent's other kinds were skipped.
#[test]
fn cr_701_34a_proliferate_picks_players_by_side_and_adds_each_kind() {
    use crabomination::effect::Effect;
    use crabomination::game::effects::EffectContext;
    use crabomination::team::{Team, TeamId};
    let mut g = multi_player_game(4);
    g.teams = vec![
        Team { id: TeamId(0), members: vec![0, 2], shared_life: None },
        Team { id: TeamId(1), members: vec![1, 3], shared_life: None },
    ];
    g.players[1].poison_counters = 2;
    g.players[1].energy = 3;
    g.players[3].rad_counters = 2;
    g.players[2].poison_counters = 1;
    g.players[0].energy = 1;
    g.resolve_effect(&Effect::Proliferate, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    assert_eq!((g.players[1].poison_counters, g.players[1].energy), (3, 4), "each kind on the chosen opponent");
    assert_eq!(g.players[3].rad_counters, 3, "an opponent's rad");
    assert_eq!(g.players[2].poison_counters, 1, "the teammate's poison stays");
    assert_eq!(g.players[0].energy, 2, "your own energy");
}

/// CR 601.2b / 701.61a — a prompting seat casts, through Osteomancer Adept, a
/// graveyard creature that has its own sacrifice cost: the forage pick, then
/// the sacrifice pick, and the spell still comes from the graveyard (finality
/// counter, forage paid). Bug fix: the inner cost ask left the card in hand,
/// so the replay cast it as a hand card — no forage, no finality counter.
#[test]
fn cr_601_2b_a_hop_cast_survives_its_inner_cost_ask() {
    use crabomination::card::{AdditionalCastCost, CardDefinition, CardType, SelectionRequirement};
    use crabomination::game::types::Target;
    let (mut g, _, gy) = granted(4);
    let fiend = g.add_card_to_graveyard(
        0,
        CardDefinition {
            name: "Test Fiend",
            cost: crabomination::mana::cost(&[crabomination::mana::generic(2)]),
            card_types: vec![CardType::Creature],
            power: 3,
            toughness: 3,
            additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
                filter: SelectionRequirement::Creature,
                count: 1,
            }],
            ..Default::default()
        },
    );
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].manual_mana = true;
    cast(&mut g, fiend).expect("asks the forage pick");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(gy[1..].to_vec()))).expect("forage pick");
    assert!(g.pending_decision.is_some(), "then the sacrifice");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fiend), "still in the graveyard while asked");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(a)))).expect("sacrifice pick");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(fiend).map(|c| c.counter_count(CounterType::Finality)), Some(1));
    assert!(g.battlefield_find(a).is_none(), "the picked Bears was sacrificed");
    assert!(gy[1..].iter().all(|id| g.exile.iter().any(|c| c.id == *id)), "the picked forage");
}

/// CR 102.3 — "add one of a counter already on each" picks the way proliferate
/// does, and a teammate's permanent is friendly: its +1/+1 counter grows. Bug
/// fix: friendliness was `controller == you`, so a 2HG teammate's creature
/// read as an enemy's and was passed over.
#[test]
fn cr_102_3_a_teammates_permanent_is_friendly_to_a_counter_pick() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::Effect;
    use crabomination::game::effects::EffectContext;
    use crabomination::team::{Team, TeamId};
    let mut g = multi_player_game(4);
    g.teams = vec![
        Team { id: TeamId(0), members: vec![0, 2], shared_life: None },
        Team { id: TeamId(1), members: vec![1, 3], shared_life: None },
    ];
    let mate = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for id in [mate, foe] {
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    }
    let eff = Effect::AddOneOfAChosenCounterToEach { filter: SelectionRequirement::Creature };
    g.resolve_effect(&eff, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    let n = |g: &GameState, id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((n(&g, mate), n(&g, foe)), (2, 1));
}
