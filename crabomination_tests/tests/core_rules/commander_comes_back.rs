//! CR 903.9a — the owner "may" put a commander that died or was exiled into
//! the command zone; a seat nobody asks leaves one that is about to return by
//! itself (`game/commander_comes_back.rs`; `meta_sweep crowned`).

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// Seat 0's commander `def`, on the battlefield.
fn table(def: CardDefinition) -> (GameState, CardId) {
    let mut g = game_with_format(crabomination::format::Format::Commander, 3);
    let id = g.seat_commanders(0, vec![def.clone()])[0];
    let mut card = g.players[0].command.remove(0);
    card.controller = 0;
    g.battlefield.push(card);
    for s in 0..3 {
        for _ in 0..5 { g.add_card_to_library(s, catalog::island()); }
    }
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    (g, id)
}

/// Seat `by` does `effect` to `id`; triggers and state-based actions follow.
fn upon(g: &mut GameState, by: usize, id: CardId, effect: Effect) {
    let events = g.resolve_effect(&effect, &EffectContext::for_spell(by, Some(Target::Permanent(id)), 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&events);
    g.check_state_based_actions();
    drain_stack(g);
}

fn home(g: &GameState, id: CardId) -> bool {
    g.players[0].command.iter().any(|c| c.id == id)
}

/// Persist, undying, and "when this dies, return it", each once.
#[test]
fn cr_903_9a_a_commander_that_returns_by_itself_stays_to_do_it() {
    for def in [
        catalog::strangleroot_geist(),
        catalog::kitchen_finks(),
        catalog::edgar_charmed_groom(),
        catalog::ojer_axonil_deepest_might(),
        catalog::harold_and_bob_first_numens(),
        catalog::fang_rokus_companion(),
        catalog::hellcat_undying_vigilante(),
    ] {
        let name = def.name;
        let (mut g, id) = table(def);
        if name.starts_with("Harold") { g.add_card_to_battlefield(0, catalog::forest()); }
        upon(&mut g, 1, id, Effect::Destroy { what: Selector::Target(0) });
        assert!(g.battlefield_find(id).is_some() && !home(&g, id), "{name} came back");
    }
}

/// ... and the next time there is nothing to wait for: it goes home.
#[test]
fn cr_903_9a_a_spent_undying_commander_goes_home() {
    let (mut g, id) = table(catalog::strangleroot_geist());
    for _ in 0..2 {
        upon(&mut g, 1, id, Effect::Destroy { what: Selector::Target(0) });
    }
    assert!(home(&g, id), "the +1/+1 counter keeps undying from returning it");
}

/// CR 603.7 — flickered until the end step, by its own ability or another's.
#[test]
fn cr_903_9a_a_flickered_commander_waits_in_exile() {
    for by in [0, 1] {
        let (mut g, id) = table(catalog::nezahal_primal_tide());
        upon(&mut g, by, id, Effect::ExileReturnToOwnerNextEndStep { what: Selector::Target(0), tapped: true });
        assert!(g.exile.iter().any(|c| c.id == id), "waits");
        for _ in 0..40 {
            if g.step == TurnStep::End && g.stack.is_empty() { break; }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(g.battlefield_find(id).is_some_and(|c| c.controller == 0));
    }
}

/// Exiled or killed for good, it goes home as before.
#[test]
fn cr_903_9a_a_commander_gone_for_good_goes_home() {
    for effect in [Effect::Exile { what: Selector::Target(0) }, Effect::Destroy { what: Selector::Target(0) }] {
        let (mut g, id) = table(catalog::nezahal_primal_tide());
        upon(&mut g, 1, id, effect);
        assert!(home(&g, id));
    }
}
