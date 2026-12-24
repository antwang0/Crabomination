//! The hundred-seventh Commander run: CR 702.16b / 603.3c — the engine's
//! source-blind trigger picks. Words of War's draw replacement, Phyrexian
//! Vindicator's reflexive damage and the trigger-mode screens picked without
//! asking the source's protection, so a protected player or creature took
//! (and fizzled) the pick while another target was legal.

use crabomination::card::{CardId, Keyword, SelectionRequirement, TriggeredAbility};
use crabomination::catalog;
use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Value};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

/// CR 702.16b — Words of War's "deals 2 damage to any target" is a red
/// source's: with the opponent protected from red it hits their creature, not
/// their face (prevented) and not nothing.
#[test]
fn words_of_war_passes_over_a_player_protected_from_red() {
    let mut g = main_phase();
    let words = g.add_card_to_battlefield(0, catalog::words_of_war());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].protection_colors_eot.insert(Color::Red);
    g.add_card_to_library(0, catalog::forest());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: words, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("the charge");
    drain_stack(&mut g);
    let mut ev = vec![];
    g.draw_one(0, &mut ev);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear), "Words of War's 2 damage went past the bear");
    assert_eq!(g.players[0].life, 20, "its controller wasn't the fallback");
}

/// CR 603.3c + 702.16b — a modal trigger whose only target for a mode is
/// protected from the source can't choose that mode: a red "2 damage to target
/// creature an opponent controls, or gain 3 life" entering opposite a lone pro-red creature gains
/// the life (the mode screen saw the creature as a legal target; the pick then
/// found none and the trigger did nothing).
#[test]
fn a_mode_whose_only_target_is_protected_from_the_source_isnt_chosen() {
    let mut g = main_phase();
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::Red));
    let warded = g.add_card_to_battlefield(1, warded);
    let mut def = catalog::grizzly_bears();
    def.cost = crabomination::mana::cost(&[crabomination::mana::r()]);
    def.triggered_abilities.push(TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
        effect: Effect::ChooseMode(vec![
            Effect::DealDamage {
                to: crabomination::effect::shortcut::target_filtered(
                    SelectionRequirement::Creature.and(SelectionRequirement::ControlledByOpponent),
                ),
                amount: Value::Const(2),
            },
            Effect::GainLife { who: crabomination::effect::Selector::You, amount: Value::Const(3) },
        ]),
    });
    let red = g.add_card_to_hand(0, def);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: red, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(warded).is_some());
    assert_eq!(g.players[0].life, 23, "the life mode was the only choosable one");
}

/// CR 702.16b — Phyrexian Vindicator's reflexive "that much damage to any
/// other target" is a white source's: with the opponent protected from white
/// it goes to their creature, not their face.
#[test]
fn phyrexian_vindicator_passes_over_a_player_protected_from_white() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let vind = g.add_card_to_battlefield(0, catalog::phyrexian_vindicator());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].protection_colors_eot.insert(Color::White);
    g.priority.player_with_priority = 1;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(crabomination::game::types::Target::Permanent(vind)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt the Vindicator");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear), "the deflected 3 went past the bear");
    assert_eq!(g.players[0].life, 20);
}

/// CR 707.10c + 702.16b — a copy's new target is checked against the copy's
/// colour: Reverberating an opponent's Lightning Bolt while they're protected
/// from red re-aims the red copy at their creature, not their face.
#[test]
fn a_copied_bolt_isnt_reaimed_at_a_player_protected_from_red() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].protection_colors_eot.insert(Color::Red);
    g.priority.player_with_priority = 1;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(crabomination::game::types::Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt seat 0");
    let rev = g.add_card_to_hand(0, catalog::reverberate());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: rev, target: Some(crabomination::game::types::Target::Permanent(bolt)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("reverberate");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear), "the red copy went past the bear");
    assert_eq!(g.players[0].life, 17, "the original still hit seat 0");
}

/// CR 303.4f + 702.16c — an Aura put onto the battlefield without being cast
/// can't be attached to a creature protected from it: Retether's Rancor skips
/// the pro-green Craw Wurm the headless pick prefers (it attached, the SBA
/// shed it at once, CR 704.5m) and enchants the Bears.
#[test]
fn an_aura_entering_uncast_skips_a_host_protected_from_it() {
    let mut g = main_phase();
    let rancor = g.add_card_to_graveyard(0, catalog::rancor());
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Green));
    g.add_card_to_battlefield(0, wurm);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let r = g.add_card_to_hand(0, catalog::retether());
    g.players[0].mana_pool.add(Color::White, 4);
    g.perform_action(GameAction::CastSpell {
        card_id: r, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("retether");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(rancor).and_then(|c| c.attached_to), Some(bear));
}

/// CR 303.4f + 702.16c — a Curse returned to the battlefield uncast isn't put
/// on a player protected from its colour (the SBA sheds it, CR 704.5m): Rise
/// to Glory's Curse of the Pierced Heart skips a pro-red seat 1 for seat 2.
#[test]
fn a_curse_entering_uncast_skips_a_player_protected_from_it() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let curse = g.add_card_to_graveyard(0, catalog::curse_of_the_pierced_heart());
    g.players[1].protection_colors_eot.insert(Color::Red);
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, Some(Target::Permanent(curse)), 0, 0);
    let mode = match &catalog::rise_to_glory().effect {
        Effect::ChooseModesCast { modes, .. } => modes[1].clone(),
        other => panic!("{other:?}"),
    };
    g.resolve_effect(&mode, &ctx).expect("return");
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(curse).and_then(|c| c.attached_to_player), Some(2));
}

/// CR 701.3b — an Aura moved onto a creature it can't legally enchant
/// doesn't move: Crown of the Ages can't put Rancor on a pro-green creature,
/// so it stays on the Bears (it moved, and the SBA binned it, CR 704.5m).
#[test]
fn cr_701_3b_an_aura_moved_onto_an_illegal_host_stays_where_it_is() {
    use crabomination::game::types::Target;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = g.add_card_to_battlefield(0, catalog::rancor());
    g.battlefield_find_mut(rancor).unwrap().attached_to = Some(bear);
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::Green));
    let warded = g.add_card_to_battlefield(0, warded);
    let crown = g.add_card_to_battlefield(0, catalog::crown_of_the_ages());
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: crown, ability_index: 0, target: Some(Target::Permanent(rancor)),
        additional_targets: vec![Target::Permanent(warded)], x_value: None, mode: None,
    })
    .expect("crown");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(rancor).and_then(|c| c.attached_to), Some(bear));
}

/// CR 701.3b + 702.16c — Enchantment Alteration's move asks the one attach
/// walker: Rancor can't go onto a pro-green creature (its own check read the
/// enchant filter only), so it stays on the Bears.
#[test]
fn enchantment_alteration_wont_move_an_aura_onto_a_host_protected_from_it() {
    use crabomination::game::types::Target;
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = g.add_card_to_battlefield(0, catalog::rancor());
    g.battlefield_find_mut(rancor).unwrap().attached_to = Some(bear);
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::Green));
    let warded = g.add_card_to_battlefield(0, warded);
    let alt = g.add_card_to_hand(0, catalog::enchantment_alteration());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: alt, target: Some(Target::Permanent(rancor)),
        additional_targets: vec![Target::Permanent(warded)], mode: None, x_value: None,
    })
    .expect("alteration");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(rancor).and_then(|c| c.attached_to), Some(bear));
}

/// CR 613.7e — an Aura moved onto a new host gets a new timestamp: Kenrith's
/// Transformation (older) moved onto a Frogified Bears now applies last, so
/// the Bears is a 3/3 Elk. Before, the move kept the old stamp (1/1 Frog).
#[test]
fn cr_613_7e_enchantment_alteration_restamps_the_moved_aura() {
    use crabomination::game::types::Target;
    let mut g = main_phase();
    let wolf = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let elk = g.add_card_to_battlefield(0, catalog::kenriths_transformation());
    g.battlefield_find_mut(elk).unwrap().attached_to = Some(wolf);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let frog = g.add_card_to_battlefield(0, catalog::frogify());
    g.battlefield_find_mut(frog).unwrap().attached_to = Some(bear);
    assert_eq!(g.computed_permanent(bear).map(|c| (c.power, c.toughness)), Some((1, 1)));
    let alt = g.add_card_to_hand(0, catalog::enchantment_alteration());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: alt, target: Some(Target::Permanent(elk)),
        additional_targets: vec![Target::Permanent(bear)], mode: None, x_value: None,
    })
    .expect("alteration");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(elk).and_then(|c| c.attached_to), Some(bear));
    assert_eq!(g.computed_permanent(bear).map(|c| (c.power, c.toughness)), Some((3, 3)));
}

/// CR 303.4f + 702.16c — Storm Herald's returned Aura skips a creature
/// protected from it: Pacifism goes on the plain Bears, not the pro-white one
/// first in line (attached there, the SBA binned it, CR 704.5m).
#[test]
fn storm_heralds_aura_skips_a_creature_protected_from_it() {
    let mut g = two_player_game();
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::White));
    g.add_card_to_battlefield(0, warded);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_graveyard(0, catalog::pacifism());
    let herald = g.add_card_to_battlefield(0, catalog::storm_herald());
    let eff = catalog::storm_herald().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_trigger(herald, 0, None, 0);
    g.resolve_effect(&eff, &ctx).unwrap();
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(bear));
}

/// CR 303.4f / 303.4i — Academy Researchers offers only an Aura that can
/// enchant it: the pricier Fertile Ground ("enchant land") was the headless
/// pick, came down on the creature and was binned (CR 704.5m); Rancor is
/// put down instead.
#[test]
fn academy_researchers_only_offers_an_aura_that_can_enchant_it() {
    let mut g = main_phase();
    let ground = g.add_card_to_hand(0, catalog::fertile_ground());
    let rancor = g.add_card_to_hand(0, catalog::rancor());
    let body = g.add_card_to_hand(0, catalog::academy_researchers());
    g.players[0].mana_pool.add(Color::Blue, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: body, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("researchers");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == ground), "Fertile Ground stays in hand");
    assert_eq!(g.battlefield_find(rancor).and_then(|c| c.attached_to), Some(body));
}

/// CR 303.4f — the "Aura attached to this" fetch (Auratouched Mage, Boonweaver
/// Giant) takes an Aura that can enchant the source: Fertile Ground ("enchant
/// land") in hand was taken first and binned (CR 704.5m); the library's
/// Rancor is found instead.
#[test]
fn the_aura_fetch_takes_one_that_can_enchant_the_source() {
    let mut g = main_phase();
    let ground = g.add_card_to_hand(0, catalog::fertile_ground());
    let rancor = g.add_card_to_library(0, catalog::rancor());
    let mage = g.add_card_to_hand(0, catalog::auratouched_mage());
    g.players[0].mana_pool.add(Color::White, 6);
    g.perform_action(GameAction::CastSpell {
        card_id: mage, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("mage");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == ground), "Fertile Ground stays in hand");
    assert_eq!(g.battlefield_find(rancor).and_then(|c| c.attached_to), Some(mage));
}
