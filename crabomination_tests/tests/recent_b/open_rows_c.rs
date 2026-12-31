//! Rows the trackers left open, closed.

use super::judge_kit::*;
use crabomination::catalog;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

fn off_the_top(g: &mut GameState, def: crabomination::card::CardDefinition) -> crabomination::card::CardId {
    super::cmdr_kit::on_top(g, 0, def)
}

/// CR 118.9 / 715.3a — Bolas's Citadel's "pay life equal to its mana value rather than pay its mana cost" is the
/// Adventure's, the right half's or the modal back's own mana value when that is what is cast.
#[test]
fn a_citadel_casts_any_face_for_its_own_life() {
    let table = |def| {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::bolass_citadel());
        let id = off_the_top(&mut g, def);
        (g, id)
    };
    let (mut g, card_id) = table(catalog::bonecrusher_giant());
    let stomp = GameAction::CastAdventure { card_id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(stomp).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (18, 18));
    assert!(g.exile.iter().any(|c| c.id == card_id), "on an adventure");

    let (mut g, card_id) = table(catalog::fire_ice());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ice = GameAction::CastSplitRight { card_id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(ice).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.battlefield_find(bear).unwrap().tapped, g.players[0].hand.len()), (18, true, 1));

    let (mut g, card_id) = table(catalog::esika_god_of_the_tree());
    let bridge = GameAction::CastSpellBack { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(bridge.clone()).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 15);
    assert_eq!(name(&g, card_id), "The Prismatic Bridge");

    // Too little life: refused, and it is still the top card, front up.
    let (mut g, card_id) = table(catalog::esika_god_of_the_tree());
    g.players[0].life = 4;
    assert!(g.perform_action(bridge.clone()).is_err() || g.players[0].life == 4);
    let top = &g.players[0].library[0];
    assert_eq!((top.id, top.definition.name), (card_id, "Esika, God of the Tree"));
}

/// CR 506.3 / 508.4 — what a person is offered to attack besides players: a planeswalker of an opponent's, and a battle
/// they don't protect, their own Siege included.
#[test]
fn the_permanents_one_may_attack() {
    let mut g = pod(2);
    let (mine, theirs) = (walker(&mut g, 0, catalog::jace_beleren(), 3), walker(&mut g, 1, catalog::jace_beleren(), 3));
    let siege = enters(&mut g, 0, catalog::invasion_of_ikoria());
    g.step = TurnStep::DeclareAttackers;
    let open = g.attackable_permanents_for(0);
    assert!(open.contains(&AttackTarget::Planeswalker(theirs)) && open.contains(&AttackTarget::Battle(siege)));
    assert!(!open.contains(&AttackTarget::Planeswalker(mine)));
    assert!(g.attackable_permanents_for(1).is_empty(), "not their turn");
}

/// Regicide's rulings: it can't target a creature of none of the noted colors, a colorless one among them.
#[test]
fn regicide_targets_only_the_noted_colors() {
    use crabomination::draft::DraftNotes;
    use crabomination::mana::Color;
    let mut g = pod(2);
    let (bear, giant) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    let golem = ready(&mut g, 1, catalog::ornithopter());
    let mut notes = DraftNotes::default();
    notes.note_colors("Regicide", &[Color::Green]);
    g.players[0].draft_notes = notes;
    let may = |id| may_cast(&g, 0, catalog::regicide(), &[Target::Permanent(id)]);
    assert_eq!((may(bear), may(giant), may(golem)), (true, false, false));
}

/// Reality Smasher prints "the target of a *spell*": an ability aimed at it is free (its Commander text).
#[test]
fn reality_smasher_hears_spells_only() {
    let mut g = pod(2);
    let smasher = catalog::commander_text(&catalog::reality_smasher()).unwrap();
    let it = ready(&mut g, 1, smasher);
    let pinger = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 0, pinger, 0, &[Target::Permanent(it)]));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(it).unwrap().damage, 1, "the ping isn't countered");
    let bolt = cast(&mut g, catalog::lightning_bolt(), &[Target::Permanent(it)]);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt));
    assert_eq!(g.battlefield_find(it).unwrap().damage, 1, "no card to discard: the Bolt is");
}

/// Conjurer's Mantle's ruling (CR 608.2h): the wearer gone before the attack trigger resolves, the types it had count.
#[test]
fn conjurers_mantle_remembers_who_wore_it() {
    let mut g = pod(2);
    let mantle = ready(&mut g, 0, catalog::conjurers_mantle());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, mantle, bear));
    let kin = off_the_top(&mut g, catalog::runeclaw_bear());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let attack = crabomination::game::types::Attack { attacker: bear, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
    assert_eq!(g.stack.len(), 1);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Search(Some(kin))]));
    destroy_in_response(&mut g, bear);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == kin));
}

/// `id` dies with the stack as it is.
fn destroy_in_response(g: &mut GameState, id: crabomination::card::CardId) {
    let ev = g.remove_to_graveyard_with_triggers(id);
    g.dispatch_triggers_for_events(&ev);
}

/// Shoreline Scout: "as long as another Merfolk entered under your control this turn", though it has died since.
#[test]
fn shoreline_scout_counts_a_merfolk_that_left() {
    let mut g = pod(2);
    let scout = enters(&mut g, 0, catalog::shoreline_scout());
    assert_eq!(super::cmdr_kit::pt(&g, scout), (1, 1), "not itself");
    let other = enters(&mut g, 0, catalog::silvergill_adept());
    assert_eq!(super::cmdr_kit::pt(&g, scout), (2, 1));
    destroy(&mut g, other);
    settle(&mut g);
    assert_eq!(super::cmdr_kit::pt(&g, scout), (2, 1));
}

/// "You may have it fight another target creature" with only your own to fight: the target must be named, the fight needn't happen.
#[test]
fn a_bot_does_not_fight_its_own_creature() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let archer = catalog::commander_text(&catalog::atzocan_archer()).unwrap();
    let fought = |whose: usize| {
        let mut g = pod(2);
        let bear = ready(&mut g, whose, catalog::grizzly_bears());
        g.players[0].wants_ui = true;
        let _ = cast(&mut g, archer.clone(), &[]);
        let mut bot = HeuristicBot::new();
        while g.pending_decision.is_some() {
            let answer = bot.next_action(&g, 0).unwrap();
            g.perform_action(answer).unwrap();
            drain_stack(&mut g);
        }
        g.battlefield_find(bear).is_none_or(|c| c.damage > 0)
    };
    assert_eq!((fought(1), fought(0)), (true, false));
}
