//! The hundred-sixteenth Commander run: CR 113.10b / 722.2a — a station
//! card's `{N+}` bands are the permanent's own abilities, so a permanent that
//! lost all abilities has none of them.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// Turn `victim` into a 1/1 Frog with no abilities (Turn to Frog, seat 1's).
fn frog(g: &mut GameState, victim: CardId) {
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(1, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 1, Some(Target::Permanent(victim)))).expect("frog");
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

fn warriors(g: &GameState) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == "Klingon Warrior").count()
}

/// CR 113.10b / 722.2a — a frogged D-7 Battle Cruiser at 3 charge counters
/// makes no Warrior at the beginning of combat.
#[test]
fn cr_113_10b_a_stripped_station_card_has_no_band_trigger() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let ship = g.add_card_to_battlefield(0, catalog::d_7_battle_cruiser());
        g.battlefield_find_mut(ship).unwrap().add_counters(CounterType::Charge, 3);
        if stripped {
            frog(&mut g, ship);
        }
        advance_to(&mut g, TurnStep::BeginCombat);
        drain_stack(&mut g);
        assert_eq!(warriors(&g), usize::from(!stripped), "stripped: {stripped}");
    }
}

/// CR 113.10b / 722.2 — a frogged Hearthhull at 8 charge counters is a 1/1
/// with neither the 8+ band's flying nor the 2+ band's activated ability.
#[test]
fn cr_113_10b_a_stripped_station_card_has_no_band_keyword_or_activation() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let hh = g.add_card_to_battlefield(0, catalog::hearthhull_the_worldseed());
        g.add_card_to_battlefield(0, catalog::forest());
        g.battlefield_find_mut(hh).unwrap().add_counters(CounterType::Charge, 8);
        if stripped {
            frog(&mut g, hh);
        }
        let cp = g.computed_permanent(hh).unwrap();
        assert_eq!(cp.keywords().contains(&Keyword::Flying), !stripped, "flying, stripped: {stripped}");
        assert_eq!((cp.power, cp.toughness), if stripped { (1, 1) } else { (6, 7) });
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.clear_sickness(hh);
        g.players[0].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: hh,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        assert_eq!(r.is_err(), stripped, "2+ ability, stripped: {stripped}: {r:?}");
    }
}

/// CR 601.2c — a cast naming slots 1+ but not a required slot 0 is refused:
/// Reckless Spite announcing `[None, a, b]` passed the slot count and cast,
/// its slot-0 destroy aimed at nobody. Naming slot 0 casts.
#[test]
fn cr_601_2c_a_slot_1_target_does_not_stand_in_for_slot_0() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spite = g.add_card_to_hand(0, catalog::reckless_spite());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 3);
    let cast = |target, additional_targets| GameAction::CastSpell {
        card_id: spite,
        target,
        additional_targets,
        mode: None,
        x_value: None,
    };
    let err = g.perform_action(cast(None, vec![Target::Permanent(a), Target::Permanent(b)]));
    assert!(err.is_err(), "slot 1 alone: {err:?}");
    assert!(g.stack.is_empty() && g.players[0].hand.iter().any(|c| c.id == spite), "nothing was cast");
    g.perform_action(cast(Some(Target::Permanent(a)), vec![Target::Permanent(b)])).expect("both slots");
    assert_eq!(g.stack.len(), 1);
}

fn lore(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.counter_count(CounterType::Lore))
}

/// CR 715.4 / 305.7 — a Saga with no chapter abilities isn't sacrificed:
/// Urza's Saga at three lore counters stays under Blood Moon (a Mountain with
/// no abilities), and goes without it.
#[test]
fn cr_715_4_a_saga_with_no_chapter_abilities_is_not_sacrificed() {
    for moon in [false, true] {
        let mut g = two_player_game();
        if moon {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        let saga = g.add_card_to_battlefield(0, catalog::urzas_saga());
        g.battlefield_find_mut(saga).unwrap().add_counters(CounterType::Lore, 3);
        g.check_state_based_actions();
        assert_eq!(g.battlefield_find(saga).is_some(), moon, "moon: {moon}");
    }
}

/// CR 715.3a / 715.3c — under Blood Moon Urza's Saga enters with no lore
/// counter and gets none as its controller's precombat main phase begins.
#[test]
fn cr_715_3c_a_saga_with_no_chapter_abilities_gets_no_lore_counters() {
    for moon in [false, true] {
        let mut g = two_player_game();
        if moon {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let saga = g.add_card_to_hand(0, catalog::urzas_saga());
        g.perform_action(GameAction::PlayLand(saga)).expect("land drop");
        drain_stack(&mut g);
        assert_eq!(lore(&g, saga), u32::from(!moon), "entering, moon: {moon}");
        g.saga_advance(saga);
        drain_stack(&mut g);
        assert_eq!(lore(&g, saga), if moon { 0 } else { 2 }, "main phase, moon: {moon}");
        assert!(g.battlefield_find(saga).is_some());
    }
}

/// Seat 0 casts Song of the Dryads on `victim`: a Forest with no abilities.
fn sing(g: &mut GameState, victim: CardId) {
    let aura = g.add_card_to_hand(0, catalog::song_of_the_dryads());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("song");
    drain_stack(g);
}

/// CR 720.3a / 113.10b — "To solve" is a triggered ability: a sung Case of
/// the Stashed Skeleton (no suspected Skeleton, so its condition holds) stays
/// unsolved at its controller's end step.
#[test]
fn cr_720_3a_a_stripped_case_is_not_solved() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let case = g.add_card_to_battlefield(0, catalog::case_of_the_stashed_skeleton());
        if stripped {
            sing(&mut g, case);
        }
        g.active_player_idx = 0;
        let mut evs = Vec::new();
        g.process_case_solves(&mut evs);
        assert_eq!(g.battlefield_find(case).unwrap().case_solved, !stripped, "stripped: {stripped}");
    }
}

/// CR 614.12 / 305.7 — "enters with" counters are the entrant's own ability,
/// read as it would exist on the battlefield: under Blood Moon Gemstone Mine
/// is a Mountain and enters with no mining counters.
#[test]
fn cr_614_12_a_blood_mooned_gemstone_mine_enters_with_no_counters() {
    for moon in [false, true] {
        let mut g = two_player_game();
        if moon {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let mine = g.add_card_to_hand(0, catalog::gemstone_mine());
        g.perform_action(GameAction::PlayLand(mine)).expect("land drop");
        let n = g.battlefield_find(mine).unwrap().counter_count(CounterType::Charge);
        assert_eq!(n, if moon { 0 } else { 3 }, "moon: {moon}");
    }
}

/// CR 614.12 / 113.10b — under Humility a Walking Ballista resolves as a
/// 1/1 with no "enters with X +1/+1 counters".
#[test]
fn cr_614_12_a_humbled_walking_ballista_enters_with_no_counters() {
    for humility in [false, true] {
        let mut g = two_player_game();
        if humility {
            g.add_card_to_battlefield(1, catalog::humility());
        }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let ballista = g.add_card_to_hand(0, catalog::walking_ballista());
        g.players[0].mana_pool.add_colorless(4);
        g.perform_action(GameAction::CastSpell {
            card_id: ballista,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: Some(2),
        })
        .expect("cast");
        drain_stack(&mut g);
        let n = g.battlefield_find(ballista).map_or(0, |c| c.counter_count(CounterType::PlusOnePlusOne));
        assert_eq!(n, if humility { 0 } else { 2 }, "humility: {humility}");
    }
}

/// CR 104.3a / 800.4a — a player put out by a "you lose the game" effect
/// leaves with a recorded cause (it read `None`: the pod report and the client
/// showed a departed seat that had never lost).
#[test]
fn cr_104_3a_a_lose_the_game_effect_records_its_cause() {
    use crabomination::effect::{Effect, PlayerRef};
    let mut g = multi_player_game(3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(&Effect::LoseGame { who: PlayerRef::You }, &EffectContext::for_ability(src, 1, None))
        .expect("lose");
    g.check_state_based_actions();
    assert!(g.players[1].eliminated && g.game_over.is_none());
    assert_eq!(g.players[1].loss_cause, Some(crabomination::player::LossCause::Other));
    assert_eq!(g.players[0].loss_cause, None);
}

/// CR 602.2b / 601.2c — an activation naming slots 1+ but not a required slot
/// 0 is refused, as the cast is: Simic Guildmage's counter move announcing
/// `[None, a, b]` used to activate with its "from" creature unnamed.
#[test]
fn cr_602_2b_an_activation_needs_its_slot_0_whatever_slots_1_name() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let mage = g.add_card_to_battlefield(0, catalog::simic_guildmage());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(a).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.players[0].mana_pool.add_colorless(2);
    let act = |target, additional_targets| GameAction::ActivateAbility {
        card_id: mage,
        ability_index: 0,
        target,
        additional_targets,
        x_value: None,
        mode: None,
    };
    let err = g.perform_action(act(None, vec![Target::Permanent(a), Target::Permanent(b)]));
    assert!(err.is_err() && g.stack.is_empty(), "slot 0 unnamed: {err:?}");
    g.perform_action(act(Some(Target::Permanent(a)), vec![Target::Permanent(b)])).expect("both slots");
    assert_eq!(g.stack.len(), 1);
}
