//! Functionality tests for the Khans-of-Tarkir Dash pack
//! (`catalog::sets::ktk`). Each test exercises the Dash alternative cost
//! (CR 702.110): haste on entry + return to hand at the next end step.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;
use crabomination::TurnStep;

fn dash(g: &mut GameState, id: crabomination::card::CardId) {
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("dash cast should succeed");
    drain_stack(g);
}

#[test]
fn dash_enters_with_haste_and_returns_to_hand_at_end_step() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::screamreach_brawler());
    // Dash {1}{R}.
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    dash(&mut g, id);

    // On the battlefield with haste.
    let brawler = g.battlefield.iter().find(|c| c.id == id).expect("dashed creature on battlefield");
    assert!(brawler.granted_keywords_eot.contains(&Keyword::Haste), "dash grants haste");

    // At the next end step it returns to its owner's hand.
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == id), "dashed creature left the battlefield");
    assert!(g.players[0].hand.iter().any(|c| c.id == id), "dashed creature returned to hand");
}

#[test]
fn normal_cast_does_not_dash_bounce() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::screamreach_brawler());
    // Pay the printed {2}{R}.
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("normal cast for {2}{R}");
    drain_stack(&mut g);

    let brawler = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert!(!brawler.granted_keywords_eot.contains(&Keyword::Haste), "no haste on a normal cast");
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id), "normal-cast creature stays on the battlefield");
}

/// Ponyback Brigade — "When this creature enters or is turned face up, create
/// three 1/1 red Goblin creature tokens. Morph {2}{R}{W}{B}." It shipped with
/// an invented dash {4}{B}{R} and no morph.
#[test]
fn ponyback_brigade_goblins_when_turned_face_up() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::ponyback_brigade());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastFaceDown { card_id: id }).expect("face down for {3}");
    drain_stack(&mut g);
    let goblins = |g: &GameState| g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Goblin").count();
    assert_eq!(goblins(&g), 0, "a face-down 2/2 has no abilities");
    for c in [Color::Red, Color::White, Color::Black] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::TurnFaceUp { card_id: id }).expect("morph {2}{R}{W}{B}");
    drain_stack(&mut g);
    assert_eq!(goblins(&g), 3, "turned face up: three Goblins");
}

#[test]
fn mardu_scout_dashes_for_one_and_red() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::mardu_scout());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    dash(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id), "Mardu Scout dashes for {{1}}{{R}}");
}

#[test]
fn lightning_berserker_pumps_for_red() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::lightning_berserker());
    g.clear_sickness(id);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("firebreathing");
    drain_stack(&mut g);
    let s = g.battlefield_find(id).unwrap();
    assert_eq!((s.power(), s.toughness()), (2, 1), "one red pumps +1/+0");
}

/// `audit_keyword_drift --invented` (alternative-cost helpers): Alesha prints
/// no Dash — the alternative cast is refused; hard cast, she has first strike.
#[test]
fn alesha_has_first_strike_and_no_dash() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::alesha_who_smiles_at_death());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    assert!(g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "no Dash");
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("hard cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).unwrap().has_keyword(&Keyword::FirstStrike), "Alesha has first strike");
}

#[test]
fn seeker_of_the_way_gains_lifelink_on_noncreature_cast() {
    let mut g = two_player_game();
    let seeker = g.add_card_to_battlefield(0, catalog::seeker_of_the_way());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Bolt");
    drain_stack(&mut g);
    let s = g.battlefield_find(seeker).unwrap();
    assert!(s.has_keyword(&Keyword::Lifelink), "Seeker gains lifelink after a noncreature spell");
    // Prowess also pumped it to 3/3.
    assert_eq!((s.power(), s.toughness()), (3, 3), "prowess pumps too");
}

#[test]
fn jeskai_elder_loots_on_combat_damage() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::jeskai_elder());
    g.clear_sickness(atk);
    // Library + hand stocked so the loot draws then discards.
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_hand(0, catalog::island());
    let hand_before = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    drain_stack(&mut g);
    // Advance through the combat-damage step so the elder connects.
    advance_to(&mut g, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 19, "unblocked 2/1 dealt 2 to the defender");
    // Combat damage fired the loot: +1 draw, -1 discard → hand unchanged.
    assert_eq!(g.players[0].hand.len(), hand_before, "loot nets zero cards");
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

#[test]
fn bloodsoaked_champion_returns_from_graveyard_after_an_attack() {
    let mut g = two_player_game();
    // Champion starts in the graveyard.
    let champ_def = catalog::bloodsoaked_champion();
    let champ = g.next_id();
    let mut inst = crabomination::card::CardInstance::new(champ, champ_def, 0);
    inst.controller = 0;
    g.players[0].graveyard.push(inst);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    // No attack yet → activation rejected.
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: champ, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "raid not satisfied → can't return");
    // Attack with another creature to satisfy raid.
    let atk = g.add_card_to_battlefield(0, catalog::screamreach_brawler());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // Mana cleared on the step change — re-add for the activation.
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: champ, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("raid satisfied → return from graveyard");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == champ), "Champion is back on the battlefield");
}

#[test]
fn raid_etb_does_nothing_without_an_attack() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::mardu_heart_piercer());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Heart-Piercer");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before, "no raid → no damage");
}

#[test]
fn raid_etb_burns_when_you_attacked_this_turn() {
    let mut g = two_player_game();
    // Attack with a creature first to satisfy raid.
    let atk = g.add_card_to_battlefield(0, catalog::screamreach_brawler());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    // Now cast Mardu Heart-Piercer post-combat: raid is satisfied → 2 damage.
    let id = g.add_card_to_hand(0, catalog::mardu_heart_piercer());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Heart-Piercer");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 2, "raid satisfied → 2 damage");
}

/// CR 400.7 / 702.109a — dash's end-step return names the permanent: a dashed
/// creature that died stays in the graveyard.
#[test]
fn a_dashed_creature_that_died_stays_in_the_graveyard() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::screamreach_brawler());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    dash(&mut g, id);
    let ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
    g.resolve_effect(
        &crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::ExactObjects(vec![id]) },
        &ctx,
    )
    .expect("destroy");
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "stays dead");
    assert!(!g.players[0].hand.iter().any(|c| c.id == id), "not returned to hand");
}
