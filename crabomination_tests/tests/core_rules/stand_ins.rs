//! The two-hundred-fourth Commander run (`meta_sweep mute` / `minted`): a
//! permanent that lost all abilities is one with none printed, and a token copy
//! enters and dies as the card would.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::effect::{shortcut, Duration, Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn upon(g: &mut GameState, id: CardId, effect: Effect) {
    let events = g
        .resolve_effect(&effect, &EffectContext::for_spell(0, Some(Target::Permanent(id)), 0, 0))
        .expect("resolves");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

fn mute(g: &mut GameState, id: CardId) {
    upon(g, id, Effect::LoseAllAbilities { what: Selector::Target(0), duration: Duration::Permanent });
}

fn destroy(g: &mut GameState, id: CardId) {
    upon(g, id, Effect::Destroy { what: Selector::Target(0) });
}

/// Seat 0's `def` on the battlefield, muted or not.
fn table(def: CardDefinition, muted: bool) -> (GameState, CardId) {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, def);
    g.clear_sickness(id);
    if muted {
        mute(&mut g, id);
    }
    g.step = TurnStep::PreCombatMain;
    (g, id)
}

fn bolt_face(g: &mut GameState) {
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("bolt");
    drain_stack(g);
}

fn to_upkeep(g: &mut GameState) {
    g.step = TurnStep::Untap;
    for _ in 0..4 {
        if g.step == TurnStep::Upkeep && g.stack.is_empty() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    drain_stack(g);
}

/// CR 613.1f / 702.12b — printed indestructible goes with the other abilities,
/// to "destroy" and to lethal damage; an indestructible counter put on later stays.
#[test]
fn cr_702_12b_a_stripped_indestructible_permanent_can_be_destroyed() {
    for (muted, counter, survives) in [(false, false, true), (true, false, false), (true, true, true)] {
        let (mut g, myr) = table(catalog::darksteel_myr(), muted);
        if counter {
            g.battlefield_find_mut(myr).unwrap().add_counters(CounterType::Indestructible, 1);
        }
        destroy(&mut g, myr);
        assert_eq!(g.battlefield_find(myr).is_some(), survives, "destroy: muted {muted} counter {counter}");
        let (mut g, myr) = table(catalog::darksteel_myr(), muted);
        if counter {
            g.battlefield_find_mut(myr).unwrap().add_counters(CounterType::Indestructible, 1);
        }
        upon(&mut g, myr, Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(5) });
        g.check_state_based_actions();
        assert_eq!(g.battlefield_find(myr).is_some(), survives, "damage: muted {muted} counter {counter}");
    }
}

/// CR 613.1f / 702.108a, 702.30a, 702.32a — keywords that are triggered
/// abilities trigger no more.
#[test]
fn cr_613_1f_a_stripped_permanent_has_no_keyword_triggers() {
    for muted in [false, true] {
        let (mut g, mage) = table(catalog::soul_scar_mage(), muted);
        bolt_face(&mut g);
        assert_eq!(g.computed_permanent(mage).unwrap().power, if muted { 1 } else { 2 }, "prowess, muted {muted}");

        let (mut g, shredder) = table(catalog::bone_shredder(), muted);
        to_upkeep(&mut g);
        assert_eq!(g.battlefield_find(shredder).is_some(), muted, "echo unpaid, muted {muted}");

        let (mut g, wire) = table(catalog::tangle_wire(), muted);
        g.battlefield_find_mut(wire).unwrap().add_counters(CounterType::Fade, 3);
        to_upkeep(&mut g);
        assert_eq!(g.battlefield_find(wire).unwrap().counter_count(CounterType::Fade), if muted { 3 } else { 2 }, "fading, muted {muted}");
    }
}

/// CR 613.1f / 702.6e — nor does a stripped Equipment's trigger on what it
/// equips, or its "when this becomes unattached" as it leaves.
#[test]
fn cr_613_1f_a_stripped_equipment_has_no_triggers() {
    for muted in [false, true] {
        for gear in [catalog::blade_of_the_bloodchief(), catalog::grafted_wargear()] {
            let name = gear.name;
            let (mut g, gear) = table(gear, muted);
            let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            g.battlefield_find_mut(gear).unwrap().attached_to = Some(bear);
            if name == "Grafted Wargear" {
                destroy(&mut g, gear);
                assert_eq!(g.battlefield_find(bear).is_some(), muted, "{name}, muted {muted}");
            } else {
                let other = g.add_card_to_battlefield(1, catalog::grizzly_bears());
                destroy(&mut g, other);
                let n = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
                assert_eq!(n, u32::from(!muted), "{name}, muted {muted}");
            }
        }
    }
}

/// CR 613.1f — walks that fire or read an ability by hand: "a spell you control
/// deals damage", "prevent all damage dealt by instants", "exile it instead".
#[test]
fn cr_613_1f_a_stripped_permanent_hears_and_changes_no_spell() {
    for muted in [false, true] {
        let (mut g, channeler) = table(catalog::flame_channeler(), muted);
        bolt_face(&mut g);
        let name = g.battlefield_find(channeler).unwrap().definition.name;
        assert_eq!(name, if muted { "Flame Channeler" } else { "Embodiment of Flame" });

        let (mut g, _) = table(catalog::energy_storm(), muted);
        let life = g.players[1].life;
        bolt_face(&mut g);
        assert_eq!(life - g.players[1].life, if muted { 3 } else { 0 }, "Energy Storm, muted {muted}");

        let (mut g, _) = table(catalog::river_songs_diary(), muted);
        bolt_face(&mut g);
        assert_eq!(g.players[0].graveyard.len(), usize::from(muted), "River Song's Diary, muted {muted}");
    }
}

/// A token copy of `def`, made by seat 0; `None` if it never entered.
fn mint(g: &mut GameState, def: CardDefinition) -> Option<CardId> {
    let name = def.name;
    let model = g.add_card_to_battlefield(1, def);
    upon(g, model, shortcut::token_copy_of(PlayerRef::You, Value::ONE, Selector::Target(0)));
    g.battlefield.iter().find(|c| c.is_token && c.definition.name == name).map(|c| c.id)
}

/// CR 714.3a / 707.2 — a token copy of a Saga enters with a lore counter, and
/// its first chapter triggers.
#[test]
fn cr_714_3a_a_token_copy_of_a_saga_starts_its_story() {
    let mut g = two_player_game();
    let saga = mint(&mut g, catalog::battle_for_bretagard()).expect("the token");
    assert_eq!(g.battlefield_find(saga).unwrap().counter_count(CounterType::Lore), 1);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Human Warrior").count(), 1);
}

/// CR 601.2 / 614.1c / 614.12 — a token was never cast, and what its card asks
/// as it enters is asked of it.
#[test]
fn cr_614_12_a_token_copy_enters_as_a_card_put_there_would() {
    let mut g = two_player_game();
    let myojin = mint(&mut g, catalog::myojin_of_lifes_web()).expect("the token");
    assert!(g.battlefield_find(myojin).unwrap().counters.is_empty(), "not cast from a hand");

    let mut g = two_player_game();
    assert!(mint(&mut g, catalog::primeval_spawn()).is_none(), "not cast: exiled instead");

    let mut g = two_player_game();
    assert!(mint(&mut g, catalog::lotus_vale()).is_none(), "no two untapped lands to sacrifice");
    let mut g = two_player_game();
    let lands: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::forest())).collect();
    assert!(mint(&mut g, catalog::lotus_vale()).is_some());
    assert!(lands.iter().all(|l| g.battlefield_find(*l).is_none()), "both sacrificed");
}

/// CR 400.7 — a trigger whose subject is gone can still move other cards: the
/// loop's "it" is not the subject (World Shaper's token died and returned no land).
#[test]
fn cr_400_7_a_departed_subject_is_not_the_card_a_loop_names() {
    let mut g = two_player_game();
    let shaper = mint(&mut g, catalog::world_shaper()).expect("the token");
    let land = g.add_card_to_graveyard(0, catalog::mountain());
    destroy(&mut g, shaper);
    assert!(g.battlefield_find(land).is_some_and(|c| c.tapped));
}

/// CR 608.2c / 603.6a — "exile those, then return them" is one exile and one
/// return: neither a watcher that left with the others nor one that comes back
/// with them misses an arrival.
#[test]
fn cr_608_2c_a_group_blink_returns_together() {
    let mut g = two_player_game();
    let warden = g.add_card_to_battlefield(0, catalog::soul_warden());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[0].life;
    for order in [[warden, bear], [bear, warden]] {
        let before = g.players[0].life;
        let def = catalog::ghostly_flicker();
        let mut ctx = EffectContext::for_spell(0, Some(Target::Permanent(order[0])), 0, 0);
        ctx.targets.push(Target::Permanent(order[1]));
        let events = g.resolve_effect(&def.effect, &ctx).expect("blinks");
        g.dispatch_triggers_for_events(&events);
        drain_stack(&mut g);
        assert_eq!(g.players[0].life - before, 1, "{order:?}");
    }
    assert_eq!(g.players[0].life - life, 2);
}

/// CR 113.8 — "you" is who controlled the trigger, though an opponent has taken
/// its source by the time a villainous choice is made.
#[test]
fn cr_113_8_a_stolen_source_leaves_you_the_ability() {
    let mut g = two_player_game();
    let emperor = g.add_card_to_battlefield(0, catalog::the_dalek_emperor());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for _ in 0..4 {
        if !g.stack.is_empty() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.stack.len(), 1, "the beginning of combat trigger");
    let steal = Effect::GainControl { what: Selector::Target(0), to: None, duration: Duration::Permanent };
    g.resolve_effect(&steal, &EffectContext::for_spell(1, Some(Target::Permanent(emperor)), 0, 0)).expect("stolen");
    drain_stack(&mut g);
    let mine: Vec<usize> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.controller).collect();
    // The chooser has only the stolen Emperor to sacrifice, or gives seat 0 a Dalek.
    assert!(mine.iter().all(|&s| s == 0), "{mine:?}");
    assert!(!mine.is_empty() || g.battlefield_find(emperor).is_none());
}

/// CR 702.63a / 614.1c — a land drop is a battlefield entry like any other:
/// vanishing's time counters, and a Metallic Mimic's counter on a Dryad Arbor.
#[test]
fn cr_702_63a_a_played_land_enters_with_its_counters() {
    let mut g = two_player_game();
    let mimic = g.add_card_to_battlefield(0, catalog::metallic_mimic());
    g.battlefield_find_mut(mimic).unwrap().chosen_creature_type = Some(CreatureType::Dryad);
    for (land, kind, n) in [
        (catalog::omenpath_to_naya(), CounterType::Time, 4),
        (catalog::dryad_arbor(), CounterType::PlusOnePlusOne, 1),
    ] {
        g.step = TurnStep::PreCombatMain;
        g.players[0].lands_played_this_turn = 0;
        let id = g.add_card_to_hand(0, land);
        g.perform_action(GameAction::PlayLand(id)).expect("land drop");
        assert_eq!(g.battlefield_find(id).unwrap().counter_count(kind), n, "{kind:?}");
    }
}

/// CR 707.9 / 702.63a — a copy put onto the battlefield is given its vanishing
/// counters once, as one that was cast is.
#[test]
fn cr_707_9_a_copy_put_onto_the_battlefield_is_seeded_once() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::flesh_duplicate());
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    g.decider = Box::new(crabomination::decision::AutoDecider);
    upon(&mut g, id, Effect::Move { what: Selector::Target(0), to });
    let c = g.battlefield_find(id).unwrap();
    assert_eq!(c.counter_count(CounterType::Time), 3, "{}", c.definition.name);
}

/// CR 601.2b / 601.2f — the X a hand-paying seat is offered is one it can pay:
/// a tax comes off it, a source that makes two mana counts for two, and with
/// no X payable the cast is refused rather than asked about.
#[test]
fn cr_601_2f_the_offered_x_is_the_largest_that_can_be_paid() {
    let offered = |rings: usize, taxed: bool, red: bool| {
        let mut g = two_player_game();
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        if red {
            g.add_card_to_battlefield(0, catalog::mountain());
        }
        for _ in 0..rings {
            g.add_card_to_battlefield(0, catalog::sol_ring());
        }
        if taxed {
            g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
        }
        let blaze = g.add_card_to_hand(0, catalog::blaze());
        let cast = GameAction::CastSpell { card_id: blaze, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).ok()?;
        match g.pending_decision.as_deref().map(|p| &p.decision) {
            Some(crabomination::decision::Decision::ChooseAmount { max, .. }) => Some(*max),
            other => panic!("asked {other:?}"),
        }
    };
    assert_eq!(offered(2, false, true), Some(4));
    assert_eq!(offered(1, true, true), Some(1), "Thalia's {{1}} is paid first");
    assert_eq!(offered(0, true, true), None, "not even X = 0");
}

/// Seat 0's `def` attacks a Commander table's seat 1 and is blocked by a
/// Serra Angel; its trigger waits as the attacker is exiled in response.
fn blocked_then_exiled(def: CardDefinition) -> (GameState, CardId) {
    let mut g = multi_player_game(3);
    for s in 0..3 {
        g.seat_commanders(s, vec![catalog::grizzly_bears()]);
    }
    let src = g.add_card_to_battlefield(0, def);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.clear_sickness(src);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    let attack = Attack { attacker: src, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).expect("attack");
    for _ in 0..12 {
        if g.step == TurnStep::DeclareBlockers && g.block_declaration_due(1) {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(angel, src)])).expect("block");
    assert_eq!(g.stack.len(), 1, "the trigger waits");
    g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &EffectContext::for_spell(1, Some(Target::Permanent(src)), 0, 0))
        .expect("exiled in response");
    (g, angel)
}

/// CR 113.7a / 608.2h — "that creature" of a block trigger is the one it was
/// blocked by, though the source has left: Engulfing Slagwurm still destroys it.
#[test]
fn cr_113_7a_a_block_trigger_outlives_its_source() {
    for def in [catalog::engulfing_slagwurm(), catalog::evil_eye_of_urborg()] {
        let name = def.name;
        let (mut g, angel) = blocked_then_exiled(def);
        drain_stack(&mut g);
        assert!(g.battlefield_find(angel).is_none(), "{name}");
    }
}

/// CR 509.1g — a creature whose attacker left combat is still a blocking
/// creature: Goblin Swine-Rider's trigger finds it.
#[test]
fn cr_509_1g_a_blocker_goes_on_blocking_after_its_attacker_leaves() {
    let (mut g, angel) = blocked_then_exiled(catalog::goblin_swine_rider());
    assert!(g.is_blocking(angel) && g.attackers_blocked_by(angel).is_empty());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(angel).unwrap().damage, 2);
}

/// CR 602.2b / 700.2a — the mode an activation named is still its mode once the
/// player has been asked which permanents to sacrifice, or whether to spend
/// what floats: Breya's -4/-4 came back as her first mode, its target illegal.
#[test]
fn cr_602_2b_an_activation_keeps_its_mode_through_its_cost_picks() {
    use crabomination::decision::{Decision, DecisionAnswer};
    for floating in [false, true] {
        let mut g = two_player_game();
        let breya = g.add_card_to_battlefield(0, catalog::breya_etherium_shaper());
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::ornithopter());
        }
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        g.players[0].mana_pool.add(Color::Red, if floating { 1 } else { 2 });
        g.perform_action(GameAction::ActivateAbility {
            card_id: breya,
            ability_index: 0,
            target: Some(Target::Permanent(angel)),
            additional_targets: vec![],
            x_value: None,
            mode: Some(1),
        })
        .expect("activate");
        let mut asked = 0;
        while let Some(d) = g.pending_decision.as_deref().map(|p| p.decision.clone()) {
            asked += 1;
            let answer = match &d {
                Decision::ChooseTarget { legal, .. } => DecisionAnswer::Target(legal[0].clone()),
                Decision::ChooseCards { candidates, min, .. } => {
                    DecisionAnswer::Cards(candidates.iter().map(|c| c.0).filter(|c| *c != breya).take(*min as usize).collect())
                }
                Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                other => panic!("asked {other:?}"),
            };
            g.submit_decision(answer).expect("the replay goes through");
        }
        assert!(asked > 0, "the sacrifice is the player's pick");
        drain_stack(&mut g);
        let c = g.computed_permanent(angel);
        assert!(c.is_none_or(|c| (c.power, c.toughness) == (0, 0)), "floating {floating}: -4/-4");
        assert_eq!(g.players[1].life, 20);
        assert!(g.battlefield_find(angel).is_none());
    }
}
