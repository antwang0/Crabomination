//! The eighty-fifth Commander run: printed subtype reads on permanents where
//! the computed type line decides (CR 205.3 / 613.1d) — prowl's damage tally,
//! Mana Echoes and Geralf's type counts, Forage's Food, the Food entry tally,
//! and mutate's resolution-time host check.

use crabomination::card::{ArtifactSubtype, CreatureType};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn flood(g: &mut GameState) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 3);
    }
    g.players[0].mana_pool.add_colorless(3);
}

/// What `amount` evaluates to for seat 0, read off a life gain.
fn value_for(g: &mut GameState, amount: Value, target: Option<Target>) -> i32 {
    let src = g.add_card_to_battlefield(0, catalog::island());
    let before = g.players[0].life;
    g.resolve_effect(&Effect::GainLife { who: Selector::You, amount }, &EffectContext::for_ability(src, 0, target))
        .expect("resolves");
    g.players[0].life - before
}

/// CR 702.76a — prowl asks whether the damage came from a creature that "had
/// any of this spell's creature types": a creature Maskwood Nexus makes every
/// type counts as every type. Bug fix: the tally read the printed line and the
/// printed changeling keyword.
#[test]
fn cr_702_76a_prowl_tally_reads_granted_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    assert!(g.players[0].prowl_any_type_this_turn, "the Bear was every creature type");
}

/// CR 205.3 — Mana Echoes counts creatures sharing a type with the entering one
/// by their current types: under Maskwood Nexus every creature shares one.
#[test]
fn cr_205_3_mana_echoes_count_reads_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let cat = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let n = value_for(&mut g, Value::CreaturesSharingTypeWith(std::sync::Arc::new(Selector::Target(0))), Some(Target::Permanent(cat)));
    assert_eq!(n, 3, "the Lions share a type with both Bears and itself");
}

/// CR 205.3 — "other Zombies that entered this turn" (Geralf) reads a creature
/// still on the battlefield by its current types.
#[test]
fn cr_205_3_entered_this_turn_type_count_reads_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].creatures_entered_this_turn.push(bear);
    assert_eq!(value_for(&mut g, Value::OtherCreaturesOfTypeEnteredThisTurn(CreatureType::Zombie), None), 1);
}

/// CR 701.61a / 613.1d — a creature under Ygra, Eater of All is a Food artifact,
/// so it can be sacrificed to forage. Bug fix: forage looked for a printed Food.
#[test]
fn cr_701_61a_forage_sacrifices_a_food_by_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::ygra_eater_of_all());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let src = g.add_card_to_battlefield(0, catalog::island());
    let forage = Effect::Forage { then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(5) }) };
    g.resolve_effect(&forage, &EffectContext::for_ability(src, 0, None)).expect("forage");
    assert!(g.battlefield_find(bear).is_none(), "the Bear was the Food sacrificed");
    assert_eq!(g.players[0].life, 25);
}

/// CR 613.1d — a creature cast under Ygra enters as a Food, and the "a Food
/// entered this turn" tally hears it.
#[test]
fn cr_613_1d_a_creature_entering_under_ygra_is_a_food_entry() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::ygra_eater_of_all());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    flood(&mut g);
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some());
    assert_eq!(g.players[0].foods_entered_this_turn, 1);
    assert!(g.computed_permanent(bear).unwrap().subtypes().artifact_subtypes.contains(&ArtifactSubtype::Food));
}

/// CR 702.140a / 702.140b — a host that became a Human before the mutating
/// spell resolves is an illegal target, so the spell enters on its own. Bug
/// fix: the resolution check read the printed type line.
#[test]
fn cr_702_140b_a_host_made_human_before_resolution_is_illegal() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let otrimi = g.add_card_to_hand(0, catalog::otrimi_the_ever_playful());
    flood(&mut g);
    g.perform_action(GameAction::CastMutate { card_id: otrimi, target: bear, on_top: true, x_value: None })
        .expect("mutate");
    // Maskwood Nexus makes the Bear every creature type — a Human.
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().mutate_stack.len(), 0, "no merge");
    assert!(g.battlefield_find(otrimi).is_some(), "Otrimi entered as its own creature");
}

fn cast_plain(g: &mut GameState, card_id: crabomination::card::CardId) {
    flood(g);
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(g);
}

/// CR 205.3 / 608.2h — Endemic Plague's "share a creature type with the
/// sacrificed creature" reads current types: the Lions, a Maskwood Nexus card,
/// were every type, so an opponent's Bear goes. Bug fix: both sides read the
/// printed line on the battlefield.
#[test]
fn cr_205_3_endemic_plague_shares_by_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    g.add_card_to_battlefield(0, catalog::savannah_lions());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let plague = g.add_card_to_hand(0, catalog::endemic_plague());
    cast_plain(&mut g, plague);
    assert!(g.battlefield_find(bear).is_none(), "the sacrificed Lions were a Bear too");
}

/// CR 614.12 — Metallic Mimic's counter looks at the entrant as it would exist
/// on the battlefield: under Maskwood Nexus a Bear is an Elf.
#[test]
fn cr_614_12_chosen_type_counter_reads_the_entrants_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let mimic = g.add_card_to_battlefield(0, catalog::metallic_mimic());
    g.battlefield_find_mut(mimic).unwrap().chosen_creature_type = Some(CreatureType::Elf);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    cast_plain(&mut g, bear);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

/// CR 701.61a / 613.1d — the forage *cost* sees a Ygra Food too: Feed the
/// Cycle is cast for {1}{B} by sacrificing the Bear. Bug fix: `can_forage` /
/// `pay_forage` looked for a printed Food, so the {B} rider was taxed on.
#[test]
fn cr_701_61a_forage_cost_sacrifices_a_food_by_current_types() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::ygra_eater_of_all());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let feed = g.add_card_to_hand(0, catalog::feed_the_cycle());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: feed,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("castable for {1}{B} by foraging");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the Bear was the Food");
    assert!(g.battlefield_find(victim).is_none());
}

/// CR 205.3 — "creatures that share a creature type with equipped creature",
/// read outside the layer gather (Holy Frazzle-Cannon's attack trigger, Call to
/// the Kindred's pick), sees a Maskwood Nexus host as every type.
#[test]
fn cr_205_3_shares_type_with_attached_host_reads_current_types() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::savannah_lions());
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(host);
    let count = Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Creature.and(R::SharesCreatureTypeWithAttachedHost))));
    let before = g.players[0].life;
    g.resolve_effect(&Effect::GainLife { who: Selector::You, amount: count }, &EffectContext::for_ability(sword, 0, None))
        .expect("resolves");
    assert_eq!(g.players[0].life - before, 2, "the Bear and the Lions");
}

/// Forage, cast as a sorcery's body so a UI seat's asks park and resume.
fn forage_sorcery(g: &mut GameState) -> crabomination::card::CardId {
    let forage = Effect::Forage { then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(5) }) };
    let card = g.add_card_to_hand(0, crabomination::card::CardDefinition {
        name: "Forage Test",
        card_types: vec![crabomination::card::CardType::Sorcery],
        effect: forage,
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    card
}

fn answer_all(g: &mut GameState, answers: Vec<crabomination::decision::DecisionAnswer>) {
    for a in answers {
        assert!(g.pending_decision.is_some(), "asked");
        g.perform_action(GameAction::SubmitDecision(a)).expect("answer");
    }
    assert!(g.pending_decision.is_none());
}

/// CR 701.61a — the forager chooses which three graveyard cards to exile.
/// Bug fix: the engine exiled the first three in zone order.
#[test]
fn cr_701_61a_forage_exiles_the_three_cards_its_controller_picks() {
    use crabomination::decision::DecisionAnswer as A;
    let mut g = main_phase();
    let gy: Vec<_> = (0..5).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    g.players[0].wants_ui = true;
    forage_sorcery(&mut g);
    answer_all(&mut g, vec![A::Bool(true), A::Cards(vec![gy[2], gy[3], gy[4]])]);
    let exiled = |id| g.exile.iter().any(|c| c.id == id);
    assert!(exiled(gy[2]) && exiled(gy[3]) && exiled(gy[4]));
    assert!(!exiled(gy[0]) && !exiled(gy[1]));
    assert_eq!(g.players[0].life, 25);
}

/// CR 701.61a — with both ways open the forager may sacrifice a Food instead,
/// and picks which Food.
#[test]
fn cr_701_61a_forage_sacrifices_the_food_its_controller_picks() {
    use crabomination::decision::DecisionAnswer as A;
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::ygra_eater_of_all());
    let first = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let second = g.add_card_to_battlefield(0, catalog::savannah_lions());
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    g.players[0].wants_ui = true;
    forage_sorcery(&mut g);
    answer_all(&mut g, vec![A::Bool(true), A::Bool(true), A::Cards(vec![second])]);
    assert!(g.battlefield_find(second).is_none(), "the picked Food");
    assert!(g.battlefield_find(first).is_some());
    assert!(g.exile.is_empty(), "nothing exiled");
}
