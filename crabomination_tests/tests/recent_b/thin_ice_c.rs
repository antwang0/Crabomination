//! "Enchanted / equipped creature has '..'": the ability is the creature's, and "you" in it whoever controls the creature (CR 109.5, 113.8),
//! not whoever controls the Aura or Equipment.

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Seat 0's `gear` on seat 1's Hill Giant (3/3).
fn on_theirs(gear: CardDefinition) -> (GameState, CardId) {
    let mut g = pod(2);
    let host = ready(&mut g, 1, catalog::hill_giant());
    let it = ready(&mut g, 0, gear);
    g.battlefield_find_mut(it).unwrap().attached_to = Some(host);
    (g, host)
}

/// The size of the host once seat 0, or seat 1, has done `act`.
fn grown_by(gear: fn() -> CardDefinition, act: fn(&mut GameState, usize, CardId)) -> [i32; 2] {
    [0, 1].map(|seat| {
        let (mut g, host) = on_theirs(gear());
        let was = pt(&g, host).0;
        g.active_player_idx = seat;
        act(&mut g, seat, host);
        settle(&mut g);
        g.computed_permanent(host).map_or(-99, |c| c.power) - was
    })
}

#[test]
fn cr_109_5_you_is_who_controls_the_creature() {
    type Act = fn(&mut GameState, usize, CardId);
    let gains: Act = |g, seat, _| gains(g, seat, 3);
    let opt: Act = |g, seat, _| {
        cast_by(g, seat, catalog::healing_salve(), &[Target::Player(seat)]);
    };
    let draw: Act = |g, seat, _| draws(g, seat, 1);
    let enters_one: Act = |g, seat, _| {
        enters(g, seat, catalog::grizzly_bears());
    };
    let dies_one: Act = |g, seat, _| {
        let it = ready(g, seat, catalog::grizzly_bears());
        destroy(g, it);
    };
    // The gear, what seat 0 or seat 1 does, and by how much it grows either way.
    let rows: [(&str, fn() -> CardDefinition, Act, [i32; 2]); 9] = [
        ("Light of Promise", catalog::light_of_promise, gains, [0, 3]),
        ("Sunbond", catalog::sunbond, gains, [0, 3]),
        ("Field-Tested Frying Pan", catalog::field_tested_frying_pan, gains, [0, 3]),
        ("Red Mage's Rapier", catalog::red_mages_rapier, opt, [0, 2]),
        ("Diviner's Wand", catalog::diviners_wand, draw, [0, 1]),
        ("Nurturing Presence", catalog::nurturing_presence, enters_one, [0, 1]),
        ("Eternal Thirst", catalog::eternal_thirst, dies_one, [1, 0]),
        ("Necrosynthesis", catalog::necrosynthesis, dies_one, [1, 1]),
        ("Astrologian's Planisphere", catalog::astrologians_planisphere, opt, [0, 1]),
    ];
    let mut wrong = vec![];
    for (name, gear, act, want) in rows {
        let got = grown_by(gear, act);
        if got != want {
            wrong.push(format!("{name}: {got:?}, not {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What the creature's hit gives goes to its controller: seat 1's, though the gear is seat 0's.
#[test]
fn cr_109_5_the_hit_is_its_controller_s() {
    let gear: [(&str, fn() -> CardDefinition); 12] = [
        ("Combat Research", catalog::combat_research),
        ("Curious Obsession", catalog::curious_obsession),
        ("Curious Inquiry", catalog::curious_inquiry),
        ("Commanding Presence", catalog::commanding_presence),
        ("Ceremonial Knife", catalog::ceremonial_knife),
        ("Biorganic Carapace", catalog::biorganic_carapace),
        ("Sixth Sense", catalog::sixth_sense),
        ("Snake Umbra", catalog::snake_umbra),
        ("Staggering Insight", catalog::staggering_insight),
        ("Sticky Fingers", catalog::sticky_fingers),
        ("The Reaver Cleaver", catalog::the_reaver_cleaver),
        ("Thief's Knife", catalog::thiefs_knife),
    ];
    let mut wrong = vec![];
    for (name, gear) in gear {
        let (mut g, host) = on_theirs(gear());
        g.active_player_idx = 1;
        g.players[1].wants_ui = false;
        script(&mut g, vec![yes(); 3]);
        let was = [0, 1].map(|s| (cards(&g, s), tokens(&g, s).len()));
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        let attack = crabomination::game::types::Attack { attacker: host, target: crabomination::game::types::AttackTarget::Player(0) };
        g.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        drain_stack(&mut g);
        let now = [0, 1].map(|s| (cards(&g, s), tokens(&g, s).len()));
        if now[0] != was[0] || now[1] == was[1] {
            wrong.push(format!("{name}: {was:?} to {now:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// An activated ability lent to it is its controller's to use (CR 602.1a), on its controller's mana.
#[test]
fn cr_602_1a_a_lent_ability_is_its_controller_s() {
    for (name, gear) in [("Thornbite Staff", catalog::thornbite_staff as fn() -> CardDefinition), ("Diviner's Wand", catalog::diviners_wand)] {
        let (g, host) = on_theirs(gear());
        let uses = |seat: usize| {
            let mut g = g.clone();
            (0..3).any(|i| activate_by(&mut g, seat, host, i, &[]) || activate_by(&mut g, seat, host, i, &[Target::Player(1 - seat)]))
        };
        assert_eq!([uses(0), uses(1)], [false, true], "{name}");
    }
}
