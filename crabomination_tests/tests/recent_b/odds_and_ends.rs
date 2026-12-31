//! Rules questions with no better home: what the two-hundred-forty-eighth run found open.

use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{GameAction, TurnStep};

use super::judge_kit::*;

/// CR 616.1 / 702.89a: of two umbra armors a person says which Aura is destroyed; a bot gives up the cheaper.
#[test]
fn a_person_names_the_umbra_that_goes() {
    for person in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let hyena = cast(&mut g, catalog::hyena_umbra(), &[perm(bear)]);
        let serpent = cast(&mut g, catalog::bear_umbra(), &[perm(bear)]);
        g.players[0].wants_ui = person;
        g.players[0].manual_mana = person;
        announce(&mut g, 1, catalog::doom_blade(), &[perm(bear)]);
        for _ in 0..2 {
            if g.pending_decision.is_none() && !g.stack.is_empty() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
        }
        if person {
            let asked = &g.pending_decision.as_ref().expect("asked").decision;
            assert!(matches!(asked, Decision::ChooseCards { min: 1, max: 1, candidates, .. } if candidates.len() == 2), "{asked:?}");
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(vec![serpent]))).unwrap();
        }
        assert!(on_board(&g, bear));
        assert_eq!((on_board(&g, hyena), on_board(&g, serpent)), (person, !person));
    }
}

/// CR 400.7: "exile it at the beginning of the next end step" lets the card be once the creature has died.
#[test]
fn an_end_step_exile_leaves_the_dead_alone() {
    for dies in [false, true] {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        let id = hand(&mut g, 0, catalog::postmortem_lunge());
        assert!(cast_x(&mut g, id, &[perm(bear)], Some(2), None) && on_board(&g, bear));
        if dies {
            destroy(&mut g, bear);
        }
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!((in_graveyard(&g, 0, bear), exiled(&g, bear)), (dies, !dies));
    }
}

/// CR 800.4a / 725.2: whoever dealt the damage has left before the crown changes hands, so it stays where it was.
#[test]
fn nobody_who_left_takes_the_crown() {
    for leaves in [false, true] {
        let mut g = pod(3);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        (g.monarch, g.initiative) = (Some(1), Some(1));
        assert!(swing_at(&mut g, bear, crabomination::game::types::AttackTarget::Player(1)));
        while g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.monarch, Some(1), "a trigger on the stack");
        if leaves {
            g.priority.player_with_priority = 0;
            g.perform_action(GameAction::Concede).unwrap();
        }
        settle(&mut g);
        let holder = if leaves { Some(1) } else { Some(0) };
        assert_eq!((g.monarch, g.initiative), (holder, holder));
    }
}
