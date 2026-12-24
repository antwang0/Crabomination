//! The eighty-sixth Commander run: CR 400.7 last-known information for a
//! resolving ability whose source left and came back under the same id, and
//! the CR 701.61a forage cost's pick.

use crabomination::card::{ActivatedAbility, CardDefinition, CardId, CardType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

/// A 2/2 persist creature: "Sacrifice this: you gain life equal to its
/// power" (or toughness).
fn persister(read: fn(std::sync::Arc<Selector>) -> Value) -> CardDefinition {
    CardDefinition {
        name: "Test Persister",
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Persist],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::GainLife { who: Selector::You, amount: read(std::sync::Arc::new(Selector::This)) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// CR 400.7 / 608.2h — "its power" on a sacrificed source reads the object
/// that was sacrificed (2/2), not the 1/1 persist returned under the same id.
/// Bug fix: `Value::PowerOf(This)` / `ToughnessOf(This)` read the live 1/1.
#[test]
fn cr_400_7_sacrificed_source_back_by_persist_reads_its_lki() {
    for read in [Value::PowerOf as fn(std::sync::Arc<Selector>) -> Value, Value::ToughnessOf] {
        let mut g = main_phase();
        let id = g.add_card_to_battlefield(0, persister(read));
        let life = g.players[0].life;
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("activates");
        drain_stack(&mut g);
        assert!(g.battlefield_find(id).is_some(), "persisted back");
        assert_eq!(g.players[0].life, life + 2, "the sacrificed 2/2, not the returned 1/1");
    }
}

/// Feed the Cycle cast by a prompting seat with two Foods and four graveyard
/// cards, answering the forage ask with `pick(foods, graveyard)`.
fn cast_feed_the_cycle(pick: impl FnOnce(&[CardId], &[CardId]) -> Vec<CardId>) -> (GameState, Vec<CardId>, Vec<CardId>) {
    use crabomination::card::{ArtifactSubtype, Subtypes};
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::types::Target;
    use crabomination::mana::Color;
    let mut g = main_phase();
    let food = || CardDefinition {
        name: "Test Food",
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..Default::default() },
        ..Default::default()
    };
    let foods = vec![g.add_card_to_battlefield(0, food()), g.add_card_to_battlefield(0, food())];
    let gy: Vec<CardId> = (0..4).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::feed_the_cycle());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].manual_mana = true;
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("suspends for the forage pick");
    assert!(g.pending_decision.is_some(), "asked how to forage");
    let answer = pick(&foods, &gy);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(answer))).expect("answer");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "Feed the Cycle resolved");
    (g, foods, gy)
}

/// CR 701.61a — forage as an additional cost: the forager picks which Food,
/// or which three graveyard cards. Bug fix: `pay_forage` always exiled the
/// first three graveyard cards.
#[test]
fn cr_701_61a_forage_cost_pays_the_picked_food_or_cards() {
    let (g, foods, gy) = cast_feed_the_cycle(|foods, _| vec![foods[1]]);
    assert!(g.battlefield_find(foods[0]).is_some() && g.battlefield_find(foods[1]).is_none(), "the second Food");
    assert!(gy.iter().all(|id| g.players[0].graveyard.iter().any(|c| c.id == *id)), "no card exiled");

    let (g, foods, gy) = cast_feed_the_cycle(|_, gy| gy[1..].to_vec());
    assert!(foods.iter().all(|id| g.battlefield_find(*id).is_some()), "no Food sacrificed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == gy[0]), "the unpicked card stays");
    assert!(gy[1..].iter().all(|id| g.exile.iter().any(|c| c.id == *id)), "the three picked cards");
}

/// CR 707.2 — a "copy, it has haste, exile/sacrifice it at end step" token
/// (Heat Shimmer) copies the copiable values: a permanent keyword grant on the
/// original is not copied. Bug fix: `CreateTokenCopiesHasteSac` copied the
/// baked definition, where `CreateTokenCopyOf` already read copiable values.
#[test]
fn cr_707_2_haste_copy_does_not_copy_a_granted_keyword() {
    use crabomination::effect::Duration;
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(
        &Effect::GrantKeyword { what: Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature), keyword: Keyword::Flying, duration: Duration::Permanent },
        &ctx,
    )
    .unwrap();
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Flying));
    let shimmer = catalog::heat_shimmer().effect;
    g.resolve_effect(&shimmer, &EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0)).unwrap();
    let token = g.battlefield.iter().find(|c| c.is_token).map(|c| c.id).expect("the copy");
    let cp = g.computed_permanent(token).unwrap();
    let kws = cp.keywords();
    assert!(kws.contains(&Keyword::Haste), "Heat Shimmer's haste");
    assert!(!kws.contains(&Keyword::Flying), "the grant stayed with the original");
}

/// A Grizzly Bears carrying a permanent Flying grant (baked into its
/// definition, as `Duration::Permanent` grants are).
fn flying_bear(g: &mut GameState, seat: usize) -> CardId {
    use crabomination::effect::Duration;
    use crabomination::game::effects::EffectContext;
    let bear = g.add_card_to_battlefield(seat, catalog::grizzly_bears());
    let what = Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature);
    g.resolve_effect(
        &Effect::GrantKeyword { what, keyword: Keyword::Flying, duration: Duration::Permanent },
        &EffectContext::for_spell(seat, None, 0, 0),
    )
    .unwrap();
    bear
}

fn flies(g: &GameState, id: CardId) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&Keyword::Flying)
}

/// CR 707.2 / 702.116a — myriad's copies and a populated token copy the
/// original's copiable values, not a permanent grant on it. Bug fix: both
/// minted from the baked definition (as did the attacking/blocking copy arms).
#[test]
fn cr_707_2_myriad_and_populate_copy_copiable_values() {
    use crabomination::effect::PlayerRef;
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::{Attack, AttackTarget};
    // Myriad: the Bears attacks seat 1; its copy attacking seat 2 has no Flying.
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let bear = flying_bear(&mut g, 0);
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.resolve_effect(&Effect::Myriad, &EffectContext::for_ability(bear, 0, None)).unwrap();
    let copy = g.battlefield.iter().find(|c| c.is_token).map(|c| c.id).expect("a myriad copy");
    assert!(flies(&g, bear) && !flies(&g, copy), "the grant stays with the original");

    // Populate: a token with a permanent grant; its populated copy has none.
    let mut g = main_phase();
    g.resolve_effect(&catalog::raise_the_alarm().effect, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    let what = Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature);
    g.resolve_effect(
        &Effect::GrantKeyword { what, keyword: Keyword::Flying, duration: crabomination::effect::Duration::Permanent },
        &EffectContext::for_spell(0, None, 0, 0),
    )
    .unwrap();
    let before: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
    g.resolve_effect(&Effect::Populate { who: PlayerRef::You }, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    let new = g.battlefield.iter().find(|c| !before.contains(&c.id)).map(|c| c.id).expect("populated");
    assert!(!flies(&g, new), "the populated copy has no granted Flying");
}
