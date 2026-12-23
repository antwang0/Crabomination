//! The two-hundred-fourth Commander run (`meta_sweep mute` / `minted`): a
//! permanent that lost all abilities is one with none printed, and a token copy
//! enters and dies as the card would.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{shortcut, Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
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
