//! Funnel replacements the combat resolver must read too (CR 614.9): the
//! thirteenth `modern_decks` Commander run's paired-path probes.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
use crabomination::game::*;

/// Seat 0's `attacker` (from `make`) swings unblocked at seat 1; `pre` runs
/// first. Returns the game after combat damage and the stack drain.
fn swing(make: fn() -> crabomination::card::CardDefinition, pre: impl FnOnce(&mut GameState)) -> (GameState, CardId) {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, make());
    g.battlefield_find_mut(atk).unwrap().summoning_sick = false;
    pre(&mut g);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: atk, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    (g, atk)
}

/// CR 614.9 — Martyrs of Korlis takes "all damage that would be dealt to you
/// by artifacts", combat damage included: an unblocked artifact creature's hit
/// lands on the untapped Martyrs (the funnel alone read it before).
#[test]
fn cr_614_9_martyrs_of_korlis_takes_artifact_combat_damage() {
    let mut martyr = None;
    let (g, _) = swing(catalog::myr_enforcer, |g| martyr = Some(g.add_card_to_battlefield(1, catalog::martyrs_of_korlis())));
    assert_eq!(g.players[1].life, 20, "the Martyrs took it");
    assert_eq!(g.battlefield_find(martyr.unwrap()).expect("alive").damage, 4, "Myr Enforcer is 4/4");
    // A nonartifact attacker still hits the player.
    let (g, _) = swing(catalog::grizzly_bears, |g| {
        g.add_card_to_battlefield(1, catalog::martyrs_of_korlis());
    });
    assert_eq!(g.players[1].life, 18);
}

/// Seat 0 activates `card`'s first ability at seat 1's face and drains.
fn activate_at_face(g: &mut GameState, card: CardId) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: card,
        ability_index: 0,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(g);
}

/// CR 113.7a / 608.2h — an ability whose source left the battlefield (Mogg
/// Fanatic, sacrificed as its cost) is still from a red source its
/// controller controlled: Torbran adds 2, as it does to a resolving spell.
#[test]
fn cr_113_7a_a_sacrificed_sources_ability_meets_torbran() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::torbran_thane_of_red_fell());
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.clear_sickness(fanatic);
    activate_at_face(&mut g, fanatic);
    assert_eq!(g.players[1].life, 17, "1 + Torbran's 2");
}

/// CR 603.10a — the same for a dies trigger (Goblin Arsonist): its source is
/// in the graveyard as the trigger resolves.
#[test]
fn cr_603_10a_a_dies_triggers_damage_meets_torbran() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::torbran_thane_of_red_fell());
    let arsonist = g.add_card_to_battlefield(0, catalog::goblin_arsonist());
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.clear_sickness(fanatic);
    // The Arsonist's "may", then its target.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fanatic,
        ability_index: 0,
        target: Some(Target::Permanent(arsonist)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(arsonist).is_none(), "the Arsonist died");
    assert_eq!(g.players[1].life, 17, "1 + Torbran's 2");
}

/// CR 702.15b / 702.2b with CR 113.7a — a sacrificed source's printed
/// lifelink and deathtouch still ride its ability's damage.
#[test]
fn cr_702_15b_a_sacrificed_lifelink_deathtouch_source_keeps_its_keywords() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let mut def = catalog::mogg_fanatic();
    def.keywords = vec![Keyword::Lifelink, Keyword::Deathtouch];
    let fanatic = g.add_card_to_battlefield(0, def);
    g.clear_sickness(fanatic);
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fanatic,
        ability_index: 0,
        target: Some(Target::Permanent(giant)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 21, "lifelink");
    assert!(g.battlefield_find(giant).is_none(), "deathtouch");
}

/// CR 615.1 with CR 113.7a — Thwart the Enemy prevents damage "creatures your
/// opponents control would deal": a sacrificed Mogg Fanatic's ping was such a
/// creature as it was sacrificed.
#[test]
fn cr_615_1_a_creature_damage_shield_meets_a_sacrificed_creatures_ability() {
    let mut g = two_player_game();
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.clear_sickness(fanatic);
    g.resolve_effect(
        &catalog::thwart_the_enemy().effect,
        &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0),
    )
    .expect("thwart");
    activate_at_face(&mut g, fanatic);
    assert_eq!(g.players[1].life, 20, "prevented");
}
