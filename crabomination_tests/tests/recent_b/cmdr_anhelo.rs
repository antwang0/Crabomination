//! Commander: the Maestros Massacre precon (NCC, Anhelo, the Painter,
//! `decks::cmdr_anhelo`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn cast_full(
    g: &mut GameState,
    seat: usize,
    id: CardId,
    target: Option<Target>,
    extra: Vec<Target>,
    mode: Option<usize>,
) -> Result<(), String> {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: extra, mode, x_value: None })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn cast(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), String> {
    cast_full(g, seat, id, target, vec![], None)
}

fn cast_casualty(g: &mut GameState, id: CardId, sac: CardId, target: Option<Target>) -> Result<(), String> {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellCasualty {
        card_id: id,
        sacrifice: sac,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .map(|_| ())
    .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn named(g: &GameState, seat: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).map(|c| c.id).collect()
}

fn run(g: &mut GameState, effect: Effect, source: CardId) {
    let mut ctx = EffectContext::for_spell(0, None, 0, 0);
    ctx.source = Some(source);
    let events = g.resolve_effect(&effect, &ctx).expect("effect");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

fn kill(g: &mut GameState, id: CardId) {
    run(g, Effect::Destroy { what: Selector::ExactObjects(vec![id]) }, id);
}

fn stock(g: &mut GameState, seat: usize, n: usize) {
    for _ in 0..n {
        g.add_card_to_library(seat, catalog::island());
    }
}

/// Anhelo — the first instant or sorcery each turn has casualty 2: the
/// sacrifice copies it.
#[test]
fn anhelo_grants_casualty_to_the_first_spell() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::anhelo_the_painter());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast_casualty(&mut g, bolt, bears, Some(Target::Player(1))).expect("casualty bolt");
    assert_eq!(g.players[1].life, 14, "the Bolt and its copy");
    assert!(g.battlefield_find(bears).is_none());
    let second = g.add_card_to_hand(0, catalog::lightning_bolt());
    let more = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(cast_casualty(&mut g, second, more, Some(Target::Player(1))).is_err(), "only the first");
}

/// Audacious Swap — the permanent is shuffled away and its owner plays their
/// new top card.
#[test]
fn audacious_swap_shuffles_and_replaces() {
    let mut g = pod(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.add_card_to_library(1, catalog::forest());
    let swap = g.add_card_to_hand(0, catalog::audacious_swap());
    cast(&mut g, 0, swap, Some(Target::Permanent(angel))).expect("swap");
    // The Angel joined a two-card library; whichever came off the top was
    // played (the Forest) or cast for free (the Angel again).
    assert_eq!(g.players[1].library.len(), 1);
    let forest_out = !named(&g, 1, "Forest").is_empty();
    let angel_back = g.battlefield_find(angel).is_some();
    assert!(forest_out ^ angel_back, "exactly one came back");
}

/// Body Count — draws per creature of yours that died this turn.
#[test]
fn body_count_draws_per_death() {
    let mut g = pod(2);
    stock(&mut g, 0, 3);
    for _ in 0..2 {
        let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        kill(&mut g, b);
    }
    let bc = g.add_card_to_hand(0, catalog::body_count());
    let hand = g.players[0].hand.len();
    cast(&mut g, 0, bc, None).expect("body count");
    assert_eq!(g.players[0].hand.len(), hand - 1 + 2);
}

/// Cormela — restricted {U}{B}{R}; dying regrows an instant or sorcery.
#[test]
fn cormela_makes_spell_mana_and_regrows() {
    let mut g = pod(2);
    let c = g.add_card_to_battlefield(0, catalog::cormela_glamour_thief());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: c,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("mana");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 3, "instant-and-sorcery-only mana");
    kill(&mut g, c);
    assert!(g.players[0].hand.iter().any(|x| x.id == bolt), "regrew the Bolt");
}

/// Cryptic Pursuit — an instant from hand manifests the top card.
#[test]
fn cryptic_pursuit_manifests() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::cryptic_pursuit());
    g.add_card_to_library(0, catalog::lightning_bolt());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, 0, bolt, Some(Target::Player(1))).expect("bolt");
    let fd: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == 0 && c.face_down).map(|c| c.id).collect();
    assert_eq!(fd.len(), 1);
    // The manifested Bolt dies: it's exiled and castable.
    kill(&mut g, fd[0]);
    assert!(g.exile.iter().any(|c| c.id == fd[0]), "exiled as an instant card");
}

/// Dogged Detective — an opponent's second draw lets it come back to hand.
#[test]
fn dogged_detective_returns_on_their_second_draw() {
    let mut g = pod(2);
    let dd = g.add_card_to_graveyard(0, catalog::dogged_detective());
    stock(&mut g, 1, 2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let mut ctx = EffectContext::for_spell(1, None, 0, 0);
    ctx.source = Some(dd);
    let ev = g.resolve_effect(&Effect::Draw { who: Selector::You, amount: Value::Const(2) }, &ctx).expect("draw");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == dd));
}

/// Double Vision — the first instant each turn is copied.
#[test]
fn double_vision_copies_the_first() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::double_vision());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, 0, bolt, Some(Target::Player(1))).expect("bolt");
    assert_eq!(g.players[1].life, 14);
    let second = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, 0, second, Some(Target::Player(1))).expect("bolt");
    assert_eq!(g.players[1].life, 11, "only the first is copied");
}

/// Drawn from Dreams — two of the top seven to hand.
#[test]
fn drawn_from_dreams_keeps_two() {
    let mut g = pod(2);
    stock(&mut g, 0, 7);
    let dd = g.add_card_to_hand(0, catalog::drawn_from_dreams());
    let hand = g.players[0].hand.len();
    cast(&mut g, 0, dd, None).expect("dreams");
    assert_eq!(g.players[0].hand.len(), hand - 1 + 2);
    assert_eq!(g.players[0].library.len(), 5);
}

/// Flawless Forgery — casts a copy of an opponent's graveyard instant.
#[test]
fn flawless_forgery_casts_their_spell() {
    let mut g = pod(2);
    let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    let ff = g.add_card_to_hand(0, catalog::flawless_forgery());
    cast(&mut g, 0, ff, Some(Target::Permanent(bolt))).expect("forgery");
    assert!(g.exile.iter().any(|c| c.id == bolt));
    assert_eq!(g.players[1].life, 17, "the copy hit the opponent");
}

/// Maestros Charm — the drain mode.
#[test]
fn maestros_charm_drains() {
    let mut g = pod(2);
    let mc = g.add_card_to_hand(0, catalog::maestros_charm());
    cast_full(&mut g, 0, mc, None, vec![], Some(1)).expect("charm");
    assert_eq!(g.players[1].life, 17);
    assert_eq!(g.players[0].life, 23);
}

/// Maestros Confluence — two -3/-3s on one creature and a goad.
#[test]
fn maestros_confluence_shrinks_and_goads() {
    let mut g = pod(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mc = g.add_card_to_hand(0, catalog::maestros_confluence());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: mc, spree_modes: vec![1, 1, 2], target: Some(Target::Permanent(angel)),
        additional_targets: vec![Target::Permanent(angel), Target::Player(1)], x_value: None,
    })
    .expect("confluence");
    drain_stack(&mut g);
    assert!(g.battlefield_find(angel).is_none(), "-6/-6");
    assert!(g.goaded_by_player(g.battlefield_find(bears).unwrap(), 0));
}

/// Maestros Confluence's goad mode goads each creature *target player*
/// controls (a player slot inside a modal cast, CR 700.2 + 601.2c): here the
/// third seat's, not the hostile one's.
#[test]
fn maestros_confluence_goads_the_targeted_players_creatures() {
    let mut g = pod(3);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let bears = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(2, catalog::hill_giant());
    let mc = g.add_card_to_hand(0, catalog::maestros_confluence());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: mc, spree_modes: vec![1, 2, 2], target: Some(Target::Permanent(angel)),
        additional_targets: vec![Target::Player(2), Target::Player(2)], x_value: None,
    })
    .expect("confluence");
    drain_stack(&mut g);
    assert!(g.goaded_by_player(g.battlefield_find(bears).unwrap(), 0));
    assert!(g.goaded_by_player(g.battlefield_find(giant).unwrap(), 0));
    assert!(!g.goaded_by_player(g.battlefield_find(angel).unwrap(), 0), "seat 1 wasn't targeted");
}

/// Make an Example — the opponent sacrifices one of their two piles.
#[test]
fn make_an_example_takes_a_pile() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    let me = g.add_card_to_hand(0, catalog::make_an_example());
    cast(&mut g, 0, me, None).expect("example");
    let left = named(&g, 1, "Grizzly Bears").len();
    assert!(left < 3, "a nonempty pile went");
}

/// Parnesse — an opponent targeting your permanent pays 4 life or is
/// countered.
#[test]
fn parnesse_taxes_targeting() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::parnesse_the_subtle_brush());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g
        .computed_permanent(bears)
        .unwrap()
        .keywords()
        .iter()
        .any(|k| matches!(k, Keyword::Ward(_))));

    // "Whenever YOU … become the target": a Bolt at Parnesse's controller is
    // countered unless its caster pays 4 life — with 3, they can't (CR
    // 702.21a, 119.4).
    let b = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].life = 3;
    g.priority.player_with_priority = 1;
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: b, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "countered");
}

/// Parnesse — "whenever you copy a spell, up to one target opponent may also
/// copy that spell": the slot is a gift, so a headless controller leaves it
/// empty (only the two Bolts it controls hit); a prompting controller names
/// seat 1, who takes the copy and aims it at seat 0 (CR 707.10c, 115.7).
#[test]
fn parnesse_offers_an_opponent_a_copy_only_when_named() {
    let bolt_then_copy = |g: &mut GameState| {
        g.players[1].life = 20;
        g.players[0].life = 20;
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let rev = g.add_card_to_hand(0, catalog::reverberate());
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("bolt");
        g.perform_action(GameAction::CastSpell {
            card_id: rev, target: Some(Target::Permanent(bolt)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("reverberate");
    };
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::parnesse_the_subtle_brush());
    bolt_then_copy(&mut g);
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 14), "no gift: two Bolts at seat 1");

    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::parnesse_the_subtle_brush());
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    bolt_then_copy(&mut g);
    for _ in 0..16 {
        if let Some(pd) = g.pending_decision.as_ref() {
            let answer = match &pd.decision {
                crabomination::decision::Decision::ChooseTarget { legal, .. } if legal.contains(&Target::Player(1)) => {
                    DecisionAnswer::Target(Target::Player(1))
                }
                crabomination::decision::Decision::ChooseTarget { legal, .. } => DecisionAnswer::Target(legal[0].clone()),
                // Seat 1 takes the copy.
                crabomination::decision::Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                other => panic!("unexpected {other:?}"),
            };
            g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
        } else if !g.stack.is_empty() {
            for _ in 0..2 {
                if g.pending_decision.is_none() {
                    g.perform_action(GameAction::PassPriority).expect("pass");
                }
            }
        } else {
            break;
        }
    }
    drain_stack(&mut g);
    // CR 707.10c — seat 1's copy aimed at seat 0 makes seat 0 "become the
    // target": Parnesse's own toll costs seat 1 4 life to keep it.
    assert_eq!(g.players[1].life, 10, "seat 0's Bolt and its copy, and Parnesse's 4-life toll");
    assert_eq!(g.players[0].life, 17, "seat 1 copied the Bolt and aimed it at seat 0");
}

/// Rekindling Phoenix — dies into an Elemental that brings it back.
#[test]
fn rekindling_phoenix_rises() {
    let mut g = pod(2);
    let rp = g.add_card_to_battlefield(0, catalog::rekindling_phoenix());
    kill(&mut g, rp);
    assert_eq!(named(&g, 0, "Elemental").len(), 1);
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(rp).is_some(), "back");
    assert!(named(&g, 0, "Elemental").is_empty());
}

/// Sinister Concierge — dying suspends itself and an opposing creature.
#[test]
fn sinister_concierge_suspends() {
    let mut g = pod(2);
    let sc = g.add_card_to_battlefield(0, catalog::sinister_concierge());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    kill(&mut g, sc);
    for id in [sc, angel] {
        let c = g.exile.iter().find(|c| c.id == id).expect("exiled");
        assert_eq!(c.counter_count(CounterType::Time), 3);
    }
}

/// Skyclave Shade — kicked, it enters with two counters; a land on your
/// turn lets it be cast from the graveyard.
#[test]
fn skyclave_shade_recurs_on_landfall() {
    let mut g = pod(2);
    let ss = g.add_card_to_graveyard(0, catalog::skyclave_shade());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let land = g.add_card_to_hand(0, catalog::swamp());
    g.perform_action(GameAction::PlayLand(land)).expect("land");
    drain_stack(&mut g);
    let c = g.players[0].graveyard.iter().find(|c| c.id == ss).expect("still in the graveyard");
    assert!(c.may_play_until.is_some(), "castable from the graveyard this turn");
}

/// Smuggler's Buggy — hides a card on entering.
#[test]
fn smugglers_buggy_hides_a_card() {
    let mut g = pod(2);
    stock(&mut g, 0, 4);
    let sb = g.add_card_to_hand(0, catalog::smugglers_buggy());
    cast(&mut g, 0, sb, None).expect("buggy");
    assert!(g.exile.iter().any(|c| c.exiled_with == Some(sb)));
}

/// Spellbinding Soprano — attacking discounts instants and sorceries.
#[test]
fn spellbinding_soprano_discounts() {
    let mut g = pod(2);
    let s = g.add_card_to_battlefield(0, catalog::spellbinding_soprano());
    g.clear_sickness(s);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: s, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.players[0].turn_spell_discounts.len(), 1);
}

/// Syrix — a Phoenix of yours dying lets you cast Syrix from the graveyard,
/// as that trigger resolves (CR 608.2g) and for its cost; it isn't left a
/// permission for later.
#[test]
fn syrix_returns_when_a_phoenix_dies() {
    let mut g = pod(2);
    let sy = g.add_card_to_graveyard(0, catalog::syrix_carrier_of_the_flame());
    let rp = g.add_card_to_battlefield(0, catalog::rekindling_phoenix());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    kill(&mut g, rp);
    assert!(g.battlefield_find(sy).is_some(), "cast as the trigger resolved");
    assert_eq!(g.players[0].mana_pool.total(), 0, "for its cost");
}

/// Syrix's end step: "if a CREATURE card left your graveyard this turn" — a
/// land regrown doesn't count; a creature card does, and Syrix deals its
/// power.
#[test]
fn syrix_burns_after_a_creature_card_leaves_the_graveyard() {
    let mut g = pod(2);
    // A bot seat aims "any target" damage at an opponent.
    g.players[0].hostile_player_targets = true;
    g.add_card_to_battlefield(0, catalog::syrix_carrier_of_the_flame());
    let land = g.add_card_to_graveyard(0, catalog::island());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let end_step = |g: &mut GameState| {
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        drain_stack(g);
    };
    let life = g.players[1].life;
    let rg = g.add_card_to_hand(0, catalog::regrowth());
    cast(&mut g, 0, rg, Some(Target::Permanent(land))).expect("regrow the land");
    end_step(&mut g);
    assert_eq!(g.players[1].life, life, "a land card isn't a creature card");
    g.step = TurnStep::PreCombatMain;
    let rg = g.add_card_to_hand(0, catalog::regrowth());
    cast(&mut g, 0, rg, Some(Target::Permanent(bear))).expect("regrow the bear");
    end_step(&mut g);
    assert_eq!(g.players[1].life, life - 3);
}

/// Waste Management — exiles two graveyard cards and makes a Rogue per
/// creature card.
#[test]
fn waste_management_makes_rogues() {
    let mut g = pod(2);
    let a = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let b = g.add_card_to_graveyard(1, catalog::hill_giant());
    let wm = g.add_card_to_hand(0, catalog::waste_management());
    cast_full(&mut g, 0, wm, Some(Target::Permanent(a)), vec![Target::Permanent(b)], None).expect("waste");
    assert_eq!(named(&g, 0, "Rogue").len(), 2);
}

/// Waste Management — CR 601.2c: the two cards come "from a single
/// graveyard" (`SameGraveyardAsTargetSlot`); kicked, it exiles *target
/// player's* graveyard, here a non-hostile seat's.
#[test]
fn waste_management_single_graveyard_and_kicked_target_player() {
    let mut g = pod(3);
    let a = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let c = g.add_card_to_graveyard(2, catalog::hill_giant());
    let wm = g.add_card_to_hand(0, catalog::waste_management());
    assert!(
        cast_full(&mut g, 0, wm, Some(Target::Permanent(a)), vec![Target::Permanent(c)], None).is_err(),
        "two graveyards"
    );
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: wm,
        target: Some(Target::Player(2)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    assert!(g.players[2].graveyard.is_empty(), "the target's graveyard");
    assert!(g.players[1].graveyard.iter().any(|x| x.id == a), "not another's");
    assert_eq!(named(&g, 0, "Rogue").len(), 1);
}

/// "Up to two target cards" (CR 601.2c: zero is a legal count) — cast with
/// none named while graveyard cards exist, Waste Management resolves making
/// no Rogue; the optional slot is read through its `Seq` (the step that
/// declares it decides).
#[test]
fn waste_management_may_name_no_cards() {
    let mut g = pod(3);
    g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let wm = g.add_card_to_hand(0, catalog::waste_management());
    cast_full(&mut g, 0, wm, None, vec![], None).expect("up to two");
    assert!(named(&g, 0, "Rogue").is_empty());
}

/// The bots' target picker spends Waste Management's optional "up to two"
/// on an opponent's graveyard and, with only the caster's own cards there,
/// declines rather than exile them (it took two of the caster's cards).
#[test]
fn waste_management_picker_spares_the_casters_graveyard() {
    let mut g = pod(2);
    g.players[0].hostile_player_targets = true;
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::hill_giant());
    let eff = catalog::waste_management().effect;
    assert_eq!(g.auto_targets_for_effect_all_slots_x(&eff, 0, None, false, None, None), (None, vec![]));
    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    assert_eq!(g.auto_targets_for_effect_all_slots_x(&eff, 0, None, false, None, None).0, Some(Target::Permanent(theirs)));
}

/// Xander's Pact — cast an opponent's exiled top card for life.
#[test]
fn xanders_pact_steals_a_spell() {
    let mut g = pod(2);
    let bolt = g.add_card_to_library(1, catalog::lightning_bolt());
    let xp = g.add_card_to_hand(0, catalog::xanders_pact());
    cast(&mut g, 0, xp, None).expect("pact");
    assert!(g.exile.iter().any(|c| c.id == bolt && c.may_play_until.is_some()));
    // "Cast spells from among them": an exiled land isn't playable.
    let land = g.add_card_to_library(1, catalog::forest());
    g.players[1].library.retain(|c| c.id == land);
    let xp = g.add_card_to_hand(0, catalog::xanders_pact());
    cast(&mut g, 0, xp, None).expect("pact");
    assert!(g.exile.iter().any(|c| c.id == land && c.may_play_until.is_none()));
}

/// Zndrsplt's Judgment — you copy your best creature, opponents bounce one.
#[test]
fn zndrsplts_judgment_friend_and_foe() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::serra_angel());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let zj = g.add_card_to_hand(0, catalog::zndrsplts_judgment());
    cast(&mut g, 0, zj, None).expect("judgment");
    assert_eq!(named(&g, 0, "Serra Angel").len(), 2);
    assert!(g.players[1].hand.iter().any(|c| c.id == bears));

    // The caster calls each player: here an opponent a friend (it copies its
    // own creature) and the other a foe.
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::serra_angel());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wurm = g.add_card_to_battlefield(2, catalog::craw_wurm());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Amount(0), // you: friend (listed first)
        DecisionAnswer::Amount(1), // player 2: friend (listed second)
        DecisionAnswer::Amount(0), // player 3: foe
    ]));
    let zj = g.add_card_to_hand(0, catalog::zndrsplts_judgment());
    cast(&mut g, 0, zj, None).expect("judgment");
    assert_eq!(named(&g, 0, "Serra Angel").len(), 2);
    assert_eq!(named(&g, 1, "Grizzly Bears").len(), 2, "a friend copies its own");
    assert!(g.players[2].hand.iter().any(|c| c.id == wurm), "a foe bounces");
}

/// CR 601.2c — each chosen goad instance needs its target player: three
/// target-bearing modes with two targets named is not a legal cast.
#[test]
fn maestros_confluence_needs_a_target_per_chosen_mode() {
    let mut g = pod(3);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let mc = g.add_card_to_hand(0, catalog::maestros_confluence());
    flood(&mut g, 0);
    let cast = |extra: Vec<Target>| GameAction::CastSpellSpree {
        card_id: mc, spree_modes: vec![1, 2, 2], target: Some(Target::Permanent(angel)),
        additional_targets: extra, x_value: None,
    };
    assert!(g.perform_action(cast(vec![Target::Player(2)])).is_err());
    assert!(g.players[0].hand.iter().any(|c| c.id == mc), "still in hand");
    g.perform_action(cast(vec![Target::Player(2), Target::Player(1)])).expect("three targets");
}

/// A bot aiming the goad mode's player slot (`player_slot_is_hostile`) picks
/// an opponent, not its own team.
#[test]
fn maestros_confluence_goad_slot_aims_at_an_opponent() {
    let mut g = pod(3);
    g.players[0].hostile_player_targets = true;
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let crabomination::effect::Effect::ChooseModesCast { modes, .. } = catalog::maestros_confluence().effect else {
        panic!("modal")
    };
    let (t, _) = g.auto_targets_for_effect_all_slots(&modes[2], 0, None);
    assert!(matches!(t, Some(Target::Player(p)) if p != 0), "{t:?}");
}

/// Syrix — "whenever ANOTHER Phoenix you control dies": Syrix's own death
/// doesn't let it cast itself back from the graveyard it just reached.
#[test]
fn syrix_doesnt_return_on_its_own_death() {
    let mut g = pod(2);
    let sy = g.add_card_to_battlefield(0, catalog::syrix_carrier_of_the_flame());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    kill(&mut g, sy);
    assert!(g.battlefield_find(sy).is_none(), "stays dead");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == sy));
}
