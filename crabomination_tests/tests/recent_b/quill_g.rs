//! Comprehensive Rules subrules no test had named: several returned at once, prevention that prevents nothing, keywords
//! with a variant, special actions, copies aimed anew, gifts and stations (CR 116, 610, 615, 702).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn with(n: usize, mine: &[Card], theirs: &[Card]) -> GameState {
    let mut g = pod(n);
    for c in mine {
        ready(&mut g, 0, c());
    }
    for c in theirs {
        ready(&mut g, 1, c());
    }
    g
}

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// CR 610.3d — two jailers gone at once let both go at once: each Warden sees the other.
#[test]
fn cr_610_3d_two_priests_gone_at_once() {
    let mut g = with(2, &[], &[catalog::soul_warden, catalog::soul_warden]);
    let held = of_name(&g, "Soul Warden");
    for id in &held {
        script(&mut g, [DecisionAnswer::Target(perm(*id))]);
        enters(&mut g, 0, catalog::banisher_priest());
    }
    assert!(held.iter().all(|&i| exiled(&g, i)));
    let was = life(&g, 1);
    cast(&mut g, catalog::wrath_of_god(), &[]);
    settle(&mut g);
    assert_eq!((named(&g, "Soul Warden"), life(&g, 1) - was), (2, 2));
}

/// CR 615.12 — what can't be prevented is dealt, and the rest of the prevention effect happens, once.
#[test]
fn cr_615_12a_a_knight_and_a_skullcrack() {
    let mut g = pod(2);
    let knight = cast(&mut g, catalog::oathsworn_knight(), &[]);
    cast(&mut g, catalog::shock(), &[perm(knight)]);
    assert_eq!((pt(&g, knight), g.battlefield_find(knight).unwrap().damage), ((3, 3), 0));
    cast(&mut g, catalog::skullcrack(), &[face(1)]);
    cast(&mut g, catalog::shock(), &[perm(knight)]);
    settle(&mut g);
    // Two damage, and one counter fewer: 2/2, and dead.
    assert!(!on_board(&g, knight));
}

/// CR 702.1c — "if it has hexproof" hands on the variant it has.
#[test]
fn cr_702_1c_a_soulflayer_of_grace() {
    let mut g = pod(2);
    let grace = bury(&mut g, 0, catalog::knight_of_grace());
    let id = hand(&mut g, 0, catalog::soulflayer());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellDelve { card_id: id, target: None, mode: None, x_value: None, delve_cards: vec![grace], additional_targets: vec![] }).unwrap();
    drain_stack(&mut g);
    assert!(has(&g, id, Keyword::FirstStrike));
    assert!(!may_cast(&g, 1, catalog::murder(), &[perm(id)]), "hexproof from black");
    assert!(may_cast(&g, 1, catalog::lightning_bolt(), &[perm(id)]));
}

/// CR 116.2e — discarding a Circling Vultures is a special action: split second doesn't mind it.
#[test]
fn cr_116_2e_vultures_under_a_split_second() {
    let mut g = pod(2);
    let bird = hand(&mut g, 0, catalog::circling_vultures());
    let wall = ready(&mut g, 0, catalog::ornithopter());
    announce(&mut g, 1, catalog::sudden_shock(), &[perm(wall)]);
    g.priority.player_with_priority = 0;
    let act = GameAction::ActivateAbility { card_id: bird, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(act).unwrap();
    assert_eq!((in_graveyard(&g, 0, bird), g.stack.len()), (true, 1), "and nothing of it is on the stack");
}

/// CR 700.2e — "an opponent chooses one": chosen as it is cast, by them.
#[test]
fn cr_700_2e_an_opponents_choice() {
    let mut g = pod(3);
    let was = cards(&g, 0);
    let lib = g.players[0].library.len();
    cast(&mut g, catalog::library_of_lat_nam(), &[]);
    if cards(&g, 0) == was {
        until(&mut g, 1, TurnStep::Draw);
        assert_eq!(cards(&g, 0), was + 3, "three cards at the next upkeep");
    } else {
        assert_eq!((cards(&g, 0), g.players[0].library.len()), (was + 1, lib - 1), "or a card searched for");
    }
}

/// CR 702.174c — a gift is given as the instant resolves, or as the permanent's trigger does; not when none was promised.
#[test]
fn cr_702_174c_gerbils_at_a_giving() {
    for promised in [true, false] {
        let mut g = with(2, &[catalog::jolly_gerbils], &[catalog::grizzly_bears]);
        let bear = of_name(&g, "Grizzly Bears")[0];
        let was = cards(&g, 0);
        let id = hand(&mut g, 0, catalog::into_the_flood_maw());
        flood(&mut g, 0);
        let cast = if promised {
            GameAction::CastGift { card_id: id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id: id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }
        };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        assert_eq!((cards(&g, 0) - was, tokens(&g, 1).len()), (usize::from(promised), usize::from(promised)));
        assert!(in_hand(&g, 1, bear));
    }
}

/// CR 701.57b — one who discovers has discovered though the library was empty.
#[test]
fn cr_701_57b_a_discovery_of_nothing() {
    let mut g = with(2, &[catalog::curator_of_suns_creation], &[]);
    g.players[0].library.clear();
    g.resolve_effect(&Effect::Discover { n: Value::Const(3), filter: None }, &crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None))
        .map(|ev| g.dispatch_triggers_for_events(&ev))
        .unwrap();
    assert_eq!(g.stack.len(), 1);
}

/// CR 122.1 — counters put on two things at once by one source, one of them doubled by its own.
#[test]
fn cr_122_1_a_ballista_fed_by_two_kinds_of_scales() {
    let mut g = with(2, &[catalog::hardened_scales, catalog::ozolith_the_shattered_spire], &[]);
    let ball = announce_x(&mut g, 0, catalog::walking_ballista(), &[], Some(1));
    drain_stack(&mut g);
    assert_eq!(count(&g, ball, PLUS), 3);
}
