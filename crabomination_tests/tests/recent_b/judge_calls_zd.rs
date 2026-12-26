//! Judge questions, thirtieth part: Rooms, prototypes, disturbed and split cards, zone by zone.

use crabomination::card::{CardId, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

/// Whether `id` has mana value `n` where it is.
fn worth(g: &GameState, id: CardId, n: u32) -> bool {
    let at = |r: R| g.evaluate_requirement_static(&r, &perm(id), 0, None);
    at(R::ManaValueAtLeast(n)) && at(R::ManaValueAtMost(n))
}

#[test]
fn cr_709_5_a_room_one_door_at_a_time() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let pool = hand(&mut g, 0, catalog::bottomless_pool_locker_room());
    assert!(worth(&g, pool, 6), "both halves, off the battlefield");
    script(&mut g, [yes()]);
    assert!(act(&mut g, GameAction::CastRoomDoor { card_id: pool, right: false }));
    assert!(in_hand(&g, 1, bear));
    assert!(worth(&g, pool, 1), "the unlocked half");
    // The other door, at sorcery speed; then it is worth both.
    let open = GameAction::UnlockRoomDoor { card_id: pool, right: true };
    g.step = TurnStep::BeginCombat;
    assert!(!act(&mut g.clone(), open.clone()));
    g.step = TurnStep::PreCombatMain;
    assert!(act(&mut g, open));
    assert!(worth(&g, pool, 6));
    let blade = ready(&mut g, 0, catalog::boros_swiftblade());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let held = cards(&g, 0);
    fight_out(&mut g, &[(blade, 1), (elf, 1)], &[]);
    assert_eq!(cards(&g, 0), held + 2, "one a time damage is dealt, double strike's two of them");
}

#[test]
fn cr_709_5_a_blinked_room_is_shut() {
    let mut g = pod(2);
    let annex = hand(&mut g, 0, catalog::unholy_annex_ritual_chamber());
    assert!(act(&mut g, GameAction::CastRoomDoor { card_id: annex, right: true }));
    assert_eq!(named(&g, "Demon"), 1);
    cast(&mut g, catalog::flicker_of_fate(), &[perm(annex)]);
    assert!(on_board(&g, annex) && worth(&g, annex, 0), "neither door is unlocked");
    assert_eq!(named(&g, "Demon"), 1);
    // Either may be opened now, and the chamber makes another.
    assert!(act(&mut g, GameAction::UnlockRoomDoor { card_id: annex, right: true }));
    assert_eq!(named(&g, "Demon"), 2);
}

#[test]
fn cr_718_a_prototype_everywhere_else() {
    let mut g = pod(2);
    let rust = hand(&mut g, 0, catalog::rust_goliath());
    assert!(worth(&g, rust, 10));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastPrototype { card_id: rust, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(worth(&g, rust, 5));
    assert_eq!(g.computed_permanent(rust).unwrap().colors.len(), 1);
    // Dead, it is a colorless card of ten; reanimated, the whole Goliath, and ten life for it.
    destroy(&mut g, rust);
    assert!(worth(&g, rust, 10));
    cast(&mut g, catalog::reanimate(), &[perm(rust)]);
    assert_eq!((pt(&g, rust), life(&g, 0)), ((10, 10), 10));
}

#[test]
fn cr_702_146_a_disturbed_angler() {
    let mut g = pod(2);
    let angler = bury(&mut g, 0, catalog::baithook_angler());
    let up = GameAction::CastDisturb { card_id: angler, target: None, additional_targets: vec![] };
    assert!(act(&mut g, up.clone()));
    assert_eq!((name(&g, angler), pt(&g, angler), flying(&g, angler)), ("Hook-Haunt Drifter", (1, 2), true));
    assert!(worth(&g, angler, 2), "its front's (CR 202.3b)");
    let mut bounced = g.clone();
    destroy(&mut g, angler);
    assert!(exiled(&g, angler));
    assert_eq!(g.exile.iter().find(|c| c.id == angler).unwrap().definition.name, "Baithook Angler");
    // Bounced it is the Angler; blinked, the Angler too.
    cast(&mut bounced, catalog::unsummon(), &[perm(angler)]);
    assert_eq!(bounced.players[0].hand.iter().find(|c| c.id == angler).unwrap().definition.name, "Baithook Angler");
    let mut g = pod(2);
    let angler = bury(&mut g, 0, catalog::baithook_angler());
    assert!(act(&mut g, up));
    cast(&mut g, catalog::cloudshift(), &[perm(angler)]);
    assert_eq!(name(&g, angler), "Baithook Angler");
}

#[test]
fn cr_702_127_an_aftermath_and_its_ways_out() {
    let mut g = pod(2);
    let cut = hand(&mut g, 0, catalog::cut_ribbons());
    let ribbons = |x| GameAction::CastAftermath { card_id: cut, target: None, additional_targets: vec![], mode: None, x_value: Some(x) };
    assert!(!act(&mut g.clone(), ribbons(3)), "from the graveyard only");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(cast_x(&mut g, cut, &[perm(bear)], None, None));
    assert!(in_graveyard(&g, 0, cut));
    let mut countered = g.clone();
    assert!(act(&mut g, ribbons(3)));
    assert_eq!(life(&g, 1), 17);
    assert!(exiled(&g, cut));
    flood(&mut countered, 0);
    countered.priority.player_with_priority = 0;
    countered.perform_action(ribbons(3)).unwrap();
    cast_by(&mut countered, 1, catalog::counterspell(), &[perm(cut)]);
    assert!(exiled(&countered, cut), "wherever it was going");
}

#[test]
fn cr_702_183_an_omen_goes_back() {
    let mut g = pod(2);
    let regent = hand(&mut g, 0, catalog::marang_river_regent());
    let held = cards(&g, 0) - 1;
    let omen = GameAction::CastOmen { card_id: regent, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, omen));
    assert_eq!(cards(&g, 0), held + 2, "three, less one");
    assert!(g.players[0].library.iter().any(|c| c.id == regent) || in_hand(&g, 0, regent) || in_graveyard(&g, 0, regent));
}

#[test]
fn cr_702_145_a_cathar_at_night() {
    use crabomination::game::types::DayNight;
    let turn = |g: &mut GameState, to| {
        let mut events = vec![];
        g.set_day_night(to, &mut events);
        g.dispatch_triggers_for_events(&events);
        settle(g);
    };
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let cathar = cast(&mut g, catalog::brutal_cathar(), &[]);
    assert!(exiled(&g, bear), "{}", asked(&g));
    // Night, and day again: it exiles another; both wait for it to leave.
    turn(&mut g, DayNight::Night);
    assert_eq!(name(&g, cathar), "Moonrage Brute");
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    turn(&mut g, DayNight::Day);
    assert!(exiled(&g, bear) && exiled(&g, elf), "{}", asked(&g));
    destroy(&mut g, cathar);
    assert!(on_board(&g, bear) && on_board(&g, elf));
}
