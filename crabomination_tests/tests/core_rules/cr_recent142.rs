//! The hundred-fourth Commander run: CR 601.2c / 702.16b / 702.11e — every
//! cast path asks one target gate (`spell_target_legal`). The alternative
//! zones (flashback, alternative costs, split halves, adventures …) asked only
//! `check_target_legality`, which can't see the spell's colour or type.

use crabomination::card::{CardId, Keyword};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Seat 0's main phase; seat 1 controls a Grizzly Bears with protection from `c`.
fn protected_bear(c: Color) -> (GameState, CardId) {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let mut def = catalog::grizzly_bears();
    def.keywords.push(Keyword::Protection(c));
    let bear = g.add_card_to_battlefield(1, def);
    (g, bear)
}

/// CR 702.34a + 702.16b — a flashback cast is a cast: Firebolt can't target a
/// pro-red creature from the graveyard any more than from the hand.
#[test]
fn a_flashback_spell_cant_target_a_creature_protected_from_its_colour() {
    let (mut g, bear) = protected_bear(Color::Red);
    let bolt = g.add_card_to_graveyard(0, catalog::firebolt());
    g.players[0].mana_pool.add(Color::Red, 5);
    let r = g.perform_action(GameAction::CastFlashback {
        card_id: bolt, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "Firebolt flashed back at a pro-red bear");
    assert!(g.stack.is_empty());
    assert_eq!(g.players[0].life, 20);
}

/// CR 118.9 + 702.16b — Snuff Out for its alternative cost still targets as a
/// black spell (no 4 life paid for a cast that can't happen).
#[test]
fn an_alternative_cost_spell_cant_target_a_creature_protected_from_its_colour() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let mut def = catalog::grizzly_bears();
    def.keywords.push(Keyword::Protection(Color::Black));
    let bear = g.add_card_to_battlefield(1, def);
    g.add_card_to_battlefield(0, catalog::swamp());
    let snuff = g.add_card_to_hand(0, catalog::snuff_out());
    let r = g.perform_action(GameAction::CastSpellAlternative {
        card_id: snuff, pitch_card: None, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    });
    assert!(r.is_err(), "Snuff Out's alternative cost aimed at a pro-black bear");
    assert_eq!(g.players[0].life, 20);
    assert!(g.battlefield_find(bear).is_some());
}

/// CR 709.3b + 702.16b — a split half is cast with that half's colour only:
/// Ice (blue) can't target a pro-blue permanent, and can target a pro-red one
/// (the card's other half, Fire, is red).
#[test]
fn a_split_half_targets_by_its_own_colour() {
    let (mut g, bear) = protected_bear(Color::Blue);
    stock_libraries(&mut g, 3);
    let ice = g.add_card_to_hand(0, catalog::fire_ice());
    g.players[0].mana_pool.add(Color::Blue, 2);
    let r = g.perform_action(GameAction::CastSplitRight {
        card_id: ice, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "Ice tapped a pro-blue bear");

    let (mut g, bear) = protected_bear(Color::Red);
    stock_libraries(&mut g, 3);
    let ice = g.add_card_to_hand(0, catalog::fire_ice());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSplitRight {
        card_id: ice, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Ice is blue; the bear is protected from red only");
    // CR 608.2b — nor does the resolution re-check read Fire's red.
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).unwrap().tapped, "Ice fizzled on the red half's colour");
}

/// CR 716.3b + 702.16b — Stomp (Bonecrusher Giant's red Adventure) can't target
/// a pro-red creature.
#[test]
fn an_adventure_cant_target_a_creature_protected_from_its_colour() {
    let (mut g, bear) = protected_bear(Color::Red);
    let giant = g.add_card_to_hand(0, catalog::bonecrusher_giant());
    g.players[0].mana_pool.add(Color::Red, 2);
    let r = g.perform_action(GameAction::CastAdventure {
        card_id: giant, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "Stomp aimed at a pro-red bear");
    assert!(g.stack.is_empty());
}

/// CR 601.2c + 702.85a — a cascaded spell is cast, so the engine's target pick
/// passes the spell's own gate: Flame Slash passes over a pro-red Craw Wurm
/// for the Grizzly Bears beside it, instead of fizzling on the Wurm.
#[test]
fn a_free_cast_repicks_a_target_its_colour_cant_reach() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::flame_slash());
    let vo = g.add_card_to_hand(0, catalog::violent_outburst());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: vo, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Violent Outburst");
    drain_stack(&mut g);
    assert!(g.battlefield_find(wurm).is_some());
    assert!(g.battlefield_find(bear).is_none(), "Flame Slash aimed at the pro-red Wurm");
}

/// CR 702.16b + 603.3d — a trigger's further slots are offered under the same
/// protection gate as its first: Capricious Efreet's (red) "up to two target
/// nonland permanents you don't control" never offers a pro-red Hill Giant.
#[test]
fn a_triggers_further_slots_skip_a_permanent_protected_from_its_source() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.add_card_to_battlefield(0, catalog::capricious_efreet());
    let mine = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mut giant = catalog::hill_giant();
    giant.keywords.push(Keyword::Protection(Color::Red));
    let giant = g.add_card_to_battlefield(1, giant);
    g.players[0].wants_ui = true;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(mine)))).expect("slot 0");
    let second = g.pending_decision.as_ref().expect("slot 1 ask");
    let Decision::ChooseTarget { legal, .. } = &second.decision else { panic!("{:?}", second.decision) };
    assert!(legal.contains(&Target::Permanent(bears)));
    assert!(!legal.contains(&Target::Permanent(giant)), "the pro-red Giant was offered");
}

/// CR 702.16b — the engine's own fill for those slots (the lead every ask
/// offers first, and what a bot answers) skips the protected permanent too: with
/// the pro-red Giant the only candidate, there's nothing to ask.
#[test]
fn a_triggers_engine_fill_skips_a_permanent_protected_from_its_source() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.add_card_to_battlefield(0, catalog::capricious_efreet());
    let mine = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let mut giant = catalog::hill_giant();
    giant.keywords.push(Keyword::Protection(Color::Red));
    let giant = g.add_card_to_battlefield(1, giant);
    g.players[0].wants_ui = true;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(mine)))).expect("slot 0");
    if let Some(pd) = g.pending_decision.as_ref()
        && let Decision::ChooseTarget { legal, .. } = &pd.decision
    {
        assert!(!legal.contains(&Target::Permanent(giant)), "the fill led with the pro-red Giant");
    }
}

/// Seat 0 casts Flametongue Kavu ("deals 4 damage to target creature") with a
/// pro-red Craw Wurm and a Grizzly Bears across the table.
fn kavu_vs_pro_red_wurm(wants_ui: bool) -> (GameState, CardId, CardId) {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].wants_ui = wants_ui;
    let ftk = g.add_card_to_hand(0, catalog::flametongue_kavu());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: ftk, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Flametongue Kavu");
    (g, wurm, bears)
}

/// CR 702.16b + 603.3d — a prompting seat's slot-0 ask for a trigger lists only
/// targets its source can reach (`legal_targets_for_filter` with a source).
#[test]
fn a_triggers_target_ask_skips_a_permanent_protected_from_its_source() {
    use crabomination::decision::Decision;
    let (mut g, wurm, bears) = kavu_vs_pro_red_wurm(true);
    for _ in 0..4 {
        if g.pending_decision.is_some() {
            break;
        }
        g.priority.player_with_priority = g.active_player_idx;
        let _ = g.perform_action(GameAction::PassPriority);
    }
    let pd = g.pending_decision.as_ref().expect("the ETB's target ask");
    let Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
    assert!(legal.contains(&Target::Permanent(bears)));
    assert!(!legal.contains(&Target::Permanent(wurm)), "the pro-red Wurm was offered");
}

/// CR 702.16b — the engine's own slot-0 pick for a non-prompting seat passes
/// over the protected Wurm for the Bears (it used to aim at the Wurm and fizzle).
#[test]
fn a_triggers_engine_pick_skips_a_permanent_protected_from_its_source() {
    let (mut g, wurm, bears) = kavu_vs_pro_red_wurm(false);
    drain_stack(&mut g);
    assert!(g.battlefield_find(wurm).is_some());
    assert!(g.battlefield_find(bears).is_none(), "the ETB aimed at the pro-red Wurm");
}

/// CR 702.16b — a directly-pushed trigger's pick (`trigger_mode_and_target`):
/// Hellkite Whelp's attack trigger passes over a pro-red Craw Wurm for the
/// Llanowar Elves beside it.
#[test]
fn an_attack_triggers_pick_skips_a_permanent_protected_from_its_source() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    let whelp = g.add_card_to_battlefield(0, catalog::hellkite_whelp());
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let elves = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    g.clear_sickness(whelp);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: whelp, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).map(|c| c.damage), Some(0));
    assert!(g.battlefield_find(elves).is_none(), "the trigger aimed at the pro-red Wurm");
}

/// CR 702.16b — a cast trigger's pick: Weaver of Lightning's "1 damage to
/// target creature an opponent controls" passes over a pro-red Craw Wurm for
/// the Llanowar Elves beside it.
#[test]
fn a_cast_triggers_pick_skips_a_permanent_protected_from_its_source() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    stock_libraries(&mut g, 3);
    g.add_card_to_battlefield(0, catalog::weaver_of_lightning());
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let elves = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let opt = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Opt");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).map(|c| c.damage), Some(0));
    assert!(g.battlefield_find(elves).is_none(), "the cast trigger aimed at the pro-red Wurm");
}

/// CR 707.10c + 702.16b — "copy that spell for each other permanent or player
/// the spell could target" (Radiate) makes no copy for a creature protected
/// from the spell's colour: a red Lightning Bolt isn't copied at a pro-red Wurm.
#[test]
fn radiate_makes_no_copy_for_a_target_the_spell_couldnt_reach() {
    use crabomination::game::types::StackItem;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let elves = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let radiate = g.add_card_to_hand(0, catalog::radiate());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.players[0].mana_pool.add_colorless(3);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bolt");
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: radiate, target: Some(Target::Permanent(bolt)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Radiate");
    g.resolve_top_of_stack().expect("Radiate resolves");
    let aims: Vec<Option<Target>> = g
        .stack
        .iter()
        .filter_map(|s| match s {
            StackItem::Spell { card, target, .. } if card.is_token => Some(target.clone()),
            _ => None,
        })
        .collect();
    assert!(aims.contains(&Some(Target::Permanent(elves))), "{aims:?}");
    assert!(!aims.contains(&Some(Target::Permanent(wurm))), "a copy was aimed at the pro-red Wurm");
}
