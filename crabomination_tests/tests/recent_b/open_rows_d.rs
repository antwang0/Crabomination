//! More rows the trackers left open, closed.

use super::cmdr_kit::*;
use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

/// The target of the trigger on top of the stack.
fn aimed_at(g: &GameState) -> Option<Target> {
    match g.stack.last() {
        Some(StackItem::Trigger { target, .. }) => target.clone(),
        _ => None,
    }
}

/// Cast `def` from `seat`'s hand and resolve it alone, whatever triggers staying on the stack.
fn lands(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition, target: Option<Target>) -> CardId {
    let card_id = hand(g, seat, def);
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let cast = GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    while g.stack.iter().any(|i| matches!(i, StackItem::Spell { .. })) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    card_id
}

/// CR 603.3d — Confusion in the Ranks: "its controller chooses *target* permanent" as the ability goes on the stack, so
/// the one named may be answered, and nothing else is swapped in its place.
#[test]
fn confusion_in_the_ranks_targets() {
    let table = || {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::confusion_in_the_ranks());
        let (bear, angel) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 2, catalog::serra_angel()));
        let signet = ready(&mut g, 1, catalog::arcane_signet());
        let mine = ready(&mut g, 0, catalog::hill_giant());
        script(&mut g, [DecisionAnswer::Target(perm(bear))]);
        let lions = lands(&mut g, 0, catalog::savannah_lions(), None);
        assert_eq!(aimed_at(&g), Some(perm(bear)));
        (g, lions, bear, [angel, signet, mine])
    };
    let whose = |g: &GameState, id| g.battlefield_find(id).map(|c| c.controller);
    let (mut g, lions, bear, others) = table();
    drain_stack(&mut g);
    assert_eq!((whose(&g, lions), whose(&g, bear)), (Some(1), Some(0)));
    assert_eq!(others.map(|id| whose(&g, id)), [Some(2), Some(1), Some(0)]);
    let (mut g, lions, bear, others) = table();
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!((whose(&g, lions), whose(&g, others[0])), (Some(0), Some(2)), "its target gone, it does nothing");
}

/// Necrotic Plague: the dead creature's controller chooses target creature *one of their opponents* controls.
#[test]
fn necrotic_plague_targets_for_the_dead_creatures_controller() {
    let mut g = pod(3);
    let host = ready(&mut g, 1, catalog::hill_giant());
    let (theirs, mine) = (ready(&mut g, 1, catalog::serra_angel()), ready(&mut g, 0, catalog::grizzly_bears()));
    let other = ready(&mut g, 2, catalog::craw_wurm());
    let plague = ready(&mut g, 0, catalog::necrotic_plague());
    g.battlefield_find_mut(plague).unwrap().attached_to = Some(host);
    script(&mut g, [DecisionAnswer::Target(perm(theirs)), DecisionAnswer::Target(perm(mine))]);
    lands(&mut g, 0, catalog::murder(), Some(perm(host)));
    // Its own creature isn't an answer: the first legal one is taken.
    let aim = aimed_at(&g);
    assert!(aim == Some(perm(mine)) || aim == Some(perm(other)), "{aim:?}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(plague).and_then(|c| c.attached_to).map(perm), aim);
}

/// CR 611.3a — with Secret Arcade unlocked your permanent spells are enchantment spells for everyone who asks, not for
/// its other half alone.
#[test]
fn secret_arcade_makes_enchantment_spells() {
    for (unlocked, def, drawn) in [
        (true, catalog::hill_giant(), 1),
        (true, catalog::arcane_signet(), 1),
        (true, catalog::divination(), 2),
        (false, catalog::hill_giant(), 0),
    ] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::mesa_enchantress());
        let room = hand(&mut g, 0, catalog::secret_arcade_dusty_parlor());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastRoomDoor { card_id: room, right: !unlocked }).unwrap();
        script(&mut g, std::iter::repeat_n(yes(), 4));
        drain_stack(&mut g);
        let held = cards(&g, 0);
        script(&mut g, std::iter::repeat_n(yes(), 4));
        cast(&mut g, def, &[]);
        assert_eq!(cards(&g, 0) - held, drawn);
    }
}

/// CR 609.4b — Abstruse Appropriation: colorless mana, and no other, spends as any color on the
/// card it exiled (a {3}{W}{W} Angel wants two of it).
#[test]
fn abstruse_appropriation_takes_colorless_for_any_color() {
    for (white, red, castable) in [(0, 0, true), (2, 0, true), (0, 3, true), (0, 4, false)] {
        let mut g = pod(2);
        let angel = ready(&mut g, 1, catalog::serra_angel());
        cast(&mut g, catalog::abstruse_appropriation(), &[perm(angel)]);
        assert!(exiled(&g, angel));
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::White, white);
        g.players[0].mana_pool.add(Color::Red, red);
        g.players[0].mana_pool.add_colorless(5 - white - red);
        let go = GameAction::CastFromZoneWithoutPaying { card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(go).is_ok(), castable, "{white} white, {red} red");
    }
}

/// Wrath of the Skies destroys everything at once: what goes with it still sees the others go (CR 603.10a).
#[test]
fn wrath_of_the_skies_is_one_destruction() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let wrath = hand(&mut g, 0, catalog::wrath_of_the_skies());
    let was = life(&g, 0);
    script(&mut g, [DecisionAnswer::Amount(2)]);
    assert!(cast_x(&mut g, wrath, &[], Some(2), None));
    drain_stack(&mut g);
    assert!(on_board(&g, angel));
    assert_eq!(life(&g, 0) - was, 3);
}

/// Fortune, Loyal Steed gone before the end of combat: one that saddled it is still sent off and back.
#[test]
fn fortune_gone_still_blinks_its_rider() {
    for gone in [false, true] {
        let mut g = pod(2);
        let fortune = ready(&mut g, 0, catalog::fortune_loyal_steed());
        let rider = ready(&mut g, 0, catalog::elvish_visionary());
        g.perform_action(GameAction::Saddle { mount: fortune, creatures: vec![rider] }).unwrap();
        drain_stack(&mut g);
        assert!(attack(&mut g, fortune, 1));
        drain_stack(&mut g);
        if gone {
            destroy(&mut g, fortune);
            drain_stack(&mut g);
        }
        let held = cards(&g, 0);
        until(&mut g, 0, TurnStep::PostCombatMain);
        drain_stack(&mut g);
        assert_eq!((on_board(&g, rider), cards(&g, 0) - held), (true, 1), "gone: {gone}");
        assert_eq!(on_board(&g, fortune), !gone);
    }
}

/// CR 614.1c — what Supper for Spiders puts onto the battlefield is no creature as it enters.
#[test]
fn supper_for_spiders_serves_no_creatures() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::soul_warden());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    let was = life(&g, 0);
    cast(&mut g, catalog::supper_for_spiders(), &[]);
    drain_stack(&mut g);
    assert_eq!((on_board(&g, bear), life(&g, 0)), (true, was));
}

/// CR 705.2 — a coin that "comes up heads" with nobody calling it is no flip won or lost (Ral Zarek's rulings).
#[test]
fn an_uncalled_coin_is_not_won() {
    let mut g = pod(2);
    let zndrsplt = ready(&mut g, 0, catalog::zndrsplt_eye_of_wisdom());
    let giant = ready(&mut g, 0, catalog::two_headed_giant());
    let held = cards(&g, 0);
    script(&mut g, [true, true].map(DecisionAnswer::Bool));
    assert!(attack(&mut g, giant, 1));
    assert!(has(&g, giant, crabomination::card::Keyword::DoubleStrike));
    assert_eq!(cards(&g, 0), held, "Zndrsplt hears no win");
    let spell = Effect::FlipCoin { count: crabomination::effect::Value::ONE, on_heads: Box::new(Effect::Noop), on_tails: Box::new(Effect::Noop) };
    script(&mut g, [DecisionAnswer::Bool(true)]);
    resolve(&mut g, &spell, zndrsplt, 0);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1, "one that is called");
}

/// CR 608.2d — "put it into your hand or graveyard", "one color word … or one basic land type": chosen as the spell resolves,
/// so an opponent responds to neither.
#[test]
fn a_choice_the_text_leaves_to_resolution_is_made_there() {
    let mut g = pod(2);
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let guidance = catalog::commander_text(&catalog::dinas_guidance()).unwrap();
    script(&mut g, [DecisionAnswer::Amount(1), DecisionAnswer::Search(Some(bear))]);
    cast(&mut g, guidance, &[]);
    assert!(in_graveyard(&g, 0, bear));
    let bend = catalog::commander_text(&catalog::mind_bend()).unwrap();
    for def in [bend, catalog::whim_of_volrath(), catalog::crystal_spray(), catalog::dream_cache()] {
        let name = def.name;
        assert!(!format!("{:?}", def.effect).contains("ChooseMode"), "{name} announces a mode");
    }
}

/// Panglacial Wurm (CR 701.23, 2006-07-15 rulings): a person searching is asked before the search, once, and the search goes on
/// either way; a pod bot takes it.
#[test]
fn one_who_searches_may_cast_the_wurm() {
    use crabomination::decision::Decision;
    let start = |manual: bool| {
        let mut g = pod(2);
        g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()]);
        g.players[0].library.clear();
        let wurm = g.add_card_to_library(0, catalog::panglacial_wurm());
        let forest = g.add_card_to_library(0, catalog::forest());
        (g.players[0].wants_ui, g.players[0].manual_mana) = (true, manual);
        let card_id = hand(&mut g, 0, catalog::rampant_growth());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        (g, wurm, forest)
    };
    for yes in [true, false] {
        let (mut g, wurm, forest) = start(true);
        let mut asked = Vec::new();
        for _ in 0..12 {
            let act = match g.pending_decision.as_ref().map(|p| p.decision.clone()) {
                Some(Decision::OptionalTrigger { source, .. }) => {
                    asked.push(source);
                    DecisionAnswer::Bool(yes)
                }
                Some(Decision::SearchLibrary { .. }) => DecisionAnswer::Search(Some(forest)),
                Some(d) => panic!("{d:?}"),
                None if g.stack.is_empty() => break,
                None => {
                    g.perform_action(GameAction::PassPriority).unwrap();
                    continue;
                }
            };
            g.perform_action(GameAction::SubmitDecision(act)).unwrap();
        }
        assert_eq!(asked, [wurm]);
        assert_eq!(g.battlefield_find(wurm).is_some(), yes);
        assert!(g.battlefield_find(forest).is_some(), "the search still found the Forest");
    }
    let (mut g, wurm, forest) = start(false);
    for _ in 0..12 {
        let act = match g.pending_decision.is_some() {
            true => GameAction::SubmitDecision(DecisionAnswer::Search(Some(forest))),
            false if g.stack.is_empty() => break,
            false => GameAction::PassPriority,
        };
        g.perform_action(act).unwrap();
    }
    assert!(g.battlefield_find(wurm).is_some() && g.battlefield_find(forest).is_some());
}
