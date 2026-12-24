//! The hundred-second Commander run: guard-bypass censuses — continuous
//! "can't be countered" asked as the counter resolves (CR 611.3a).

use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn cast(g: &mut GameState, seat: usize, id: crabomination::card::CardId, target: Option<Target>) {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
}

/// Grizzly Bears on the stack under an opponent's Counterspell.
fn bear_under_counterspell(g: &mut GameState) -> crabomination::card::CardId {
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    stock_libraries(g, 5);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(g, 0, bear, None);
    let cs = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(g, 1, cs, Some(Target::Permanent(bear)));
    bear
}

/// CR 611.3a + Veil of Summer ruling (2019-07-12: "When that spell or ability
/// resolves, your spell won't be countered") — Veil cast in response to a
/// counterspell saves the spell already on the stack. The grant was read only
/// as a spell was cast.
#[test]
fn veil_of_summer_in_response_saves_the_spell_on_the_stack() {
    let mut g = two_player_game();
    let bear = bear_under_counterspell(&mut g);
    let veil = g.add_card_to_hand(0, catalog::veil_of_summer());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, 0, veil, None);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the Bears resolved");
}

/// CR 611.3a — Destiny Spinner's "can't be countered" applies only while it's
/// on the battlefield (its ruling): killed in response, the creature spell it
/// covered at cast is counterable again. The flag was frozen at cast.
#[test]
fn destiny_spinner_killed_in_response_unlocks_the_counter() {
    let mut g = two_player_game();
    let spinner = g.add_card_to_battlefield(0, catalog::destiny_spinner());
    let bear = bear_under_counterspell(&mut g);
    let murder = g.add_card_to_hand(1, catalog::murder());
    g.players[1].mana_pool.add(Color::Black, 3);
    cast(&mut g, 1, murder, Some(Target::Permanent(spinner)));
    drain_stack(&mut g);
    assert!(g.battlefield_find(spinner).is_none());
    assert!(g.battlefield_find(bear).is_none(), "the Bears were countered");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear));
}

/// Autumn's Veil ("spells you control can't be countered by blue or black
/// spells this turn") also stops a counter that sends the spell elsewhere —
/// Memory Lapse put the Bears on top of the library (CR 701.6a: still a
/// counter). The to-zone arm skipped the colour shield.
#[test]
fn autumns_veil_stops_memory_lapse() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    stock_libraries(&mut g, 5);
    let veil = g.add_card_to_hand(0, catalog::autumns_veil());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, 0, veil, None);
    drain_stack(&mut g);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, 0, bear, None);
    let lapse = g.add_card_to_hand(1, catalog::memory_lapse());
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(&mut g, 1, lapse, Some(Target::Permanent(bear)));
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the Bears resolved");
}

/// CR 707.2 / 707.10 — a copy copies the spell's text and its X, so a copy of
/// Banefire with X = 5 can't be countered either. Copies were stamped
/// counterable whatever their text said.
#[test]
fn a_copy_of_an_uncounterable_banefire_cant_be_countered() {
    use crabomination::game::types::StackItem;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    stock_libraries(&mut g, 5);
    let fire = g.add_card_to_hand(0, catalog::banefire());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.players[0].mana_pool.add_colorless(5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: fire, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(5),
    })
    .expect("Banefire");
    let rev = g.add_card_to_hand(0, catalog::reverberate());
    cast(&mut g, 0, rev, Some(Target::Permanent(fire)));
    g.resolve_top_of_stack().expect("copy Banefire");
    let copy = g.stack.iter().rev().find_map(|s| match s {
        StackItem::Spell { card, .. } if card.is_token => Some(card.id),
        _ => None,
    });
    let cs = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(&mut g, 1, cs, Some(Target::Permanent(copy.expect("a copy on the stack"))));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 10, "both Banefires dealt 5");
}

/// CR 115.7 + 702.11b — Spellskite can't move an opponent's ability onto
/// itself while it has hexproof: the new target must be legal for the
/// *ability's* controller. The ability branch asked Spellskite's controller.
#[test]
fn a_hexproof_spellskite_cant_take_an_opponents_ability() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let mut def = catalog::spellskite();
    def.keywords.push(Keyword::Hexproof);
    let skite = g.add_card_to_battlefield(0, def);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let tim = g.add_card_to_battlefield(1, catalog::prodigal_sorcerer());
    g.clear_sickness(tim);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: tim, ability_index: 0,
        target: Some(Target::Permanent(bear)), additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("ping the bear");
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: skite, ability_index: 0,
        target: Some(Target::Permanent(g.top_ability_of(tim).expect("an ability on the stack"))),
        additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("activate Spellskite at the ability");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(skite).unwrap().damage, 0, "Spellskite untouched");
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 1, "the ping stayed on the bear");
}

/// CR 115.7 — a changed target must be legal *for the spell*: its
/// controller's view of hexproof and its source's colour for protection.
/// Redirect (cast by player 1) can't move player 0's Lightning Bolt onto a
/// pro-red creature, but can move it onto player 0's own hexproof creature.
/// The retarget pool was enumerated as the Redirect caster with no source.
#[test]
fn redirect_obeys_the_spells_own_controller_and_source() {
    use crabomination::card::Keyword;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::StackItem;
    for (pick_pro_red, legal) in [(true, false), (false, true)] {
        let mut g = two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        stock_libraries(&mut g, 5);
        let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let mut pro = catalog::grizzly_bears();
        pro.keywords.push(Keyword::Protection(Color::Red));
        let pro_red = g.add_card_to_battlefield(1, pro);
        let mut hex = catalog::grizzly_bears();
        hex.keywords.push(Keyword::Hexproof);
        let my_hexproof = g.add_card_to_battlefield(0, hex);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(Color::Red, 1);
        cast(&mut g, 0, bolt, Some(Target::Permanent(theirs)));
        let redirect = g.add_card_to_hand(1, catalog::redirect());
        g.players[1].mana_pool.add(Color::Blue, 2);
        cast(&mut g, 1, redirect, Some(Target::Permanent(bolt)));
        let pick = if pick_pro_red { pro_red } else { my_hexproof };
        g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Target(Target::Permanent(pick))]));
        g.resolve_top_of_stack().expect("Redirect");
        let now = g.stack.iter().find_map(|s| match s {
            StackItem::Spell { card, target, .. } if card.id == bolt => target.clone(),
            _ => None,
        });
        assert_eq!(now == Some(Target::Permanent(pick)), legal, "pick_pro_red {pick_pro_red}: {now:?}");
    }
}

/// CR 115.7 + 702.16b — Spellskite with protection from red can't take a
/// Lightning Bolt (spell leg) or a red source's ping (ability leg). Its
/// redirect asked only `check_target_legality_with_source`, which doesn't
/// read a permanent's protection.
#[test]
fn a_pro_red_spellskite_cant_take_a_red_spell() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let mut def = catalog::spellskite();
    def.keywords.push(Keyword::Protection(Color::Red));
    let skite = g.add_card_to_battlefield(0, def);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, 1, bolt, Some(Target::Permanent(bear)));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: skite, ability_index: 0,
        target: Some(Target::Permanent(bolt)), additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("activate Spellskite at the Bolt");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the Bolt stayed on the bear");
    assert_eq!(g.battlefield_find(skite).unwrap().damage, 0);
}

/// CR 711.8 — Memory Lapse on a disturbed Generous Soul puts Beloved Beggar on
/// top of its owner's library: off the stack the card shows its front face.
/// Bug fix: the to-zone counter left it transformed (precon seat Falthis and
/// Kydele, seed 0x1859 — a debug-invariant panic).
#[test]
fn memory_lapse_on_a_disturbed_spell_tops_its_front_face() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let beggar = g.add_card_to_graveyard(0, catalog::beloved_beggar());
    g.players[0].mana_pool.add(Color::White, 6);
    g.perform_action(GameAction::CastDisturb { card_id: beggar, target: None, additional_targets: vec![] })
        .expect("disturb");
    let lapse = g.add_card_to_hand(1, catalog::memory_lapse());
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(&mut g, 1, lapse, Some(Target::Permanent(beggar)));
    drain_stack(&mut g);
    let top = g.players[0].library.first().expect("on top");
    assert_eq!(top.id, beggar);
    assert!(!top.transformed);
    assert_eq!(top.definition.name, "Beloved Beggar");
}

/// CR 115.1 / 601.2c — a target sent for an untargeted sorcery is refused at
/// the cast (it was stored, and a Wrath whose stray creature left in response
/// fizzled, CR 608.2b). An Aura's enchant slot still takes one.
#[test]
fn cr_601_2c_a_target_for_an_untargeted_spell_is_refused() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wrath = g.add_card_to_hand(0, catalog::wrath_of_god());
    let pacifism = g.add_card_to_hand(0, catalog::pacifism());
    g.players[0].mana_pool.add(Color::White, 6);
    for t in [Target::Permanent(bear), Target::Player(1)] {
        let r = g.perform_action(GameAction::CastSpell {
            card_id: wrath, target: Some(t), additional_targets: vec![], mode: None, x_value: None,
        });
        assert!(matches!(r, Err(GameError::InvalidTarget)), "{r:?}");
        assert!(g.players[0].hand.iter().any(|c| c.id == wrath));
    }
    cast(&mut g, 0, pacifism, Some(Target::Permanent(bear)));
}

/// CR 115.1 / 601.2c — Reversal of Fortune's "target opponent" is a target: it
/// had no slot, so its caster was accepted and the bot cast it with none. The
/// caster is refused; the auto-picker names the opponent.
#[test]
fn cr_115_1_reversal_of_fortune_targets_an_opponent() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spell = g.add_card_to_hand(0, catalog::reversal_of_fortune());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(4);
    let def = catalog::reversal_of_fortune();
    assert_eq!(g.auto_target_for_effect(&def.effect, 0), Some(Target::Player(1)));
    let r = g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "{r:?}");
    assert!(g.players[0].hand.iter().any(|c| c.id == spell));
}
