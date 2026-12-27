//! Cards whose run in `meta_sweep told`, read beside the text, showed something else.

use crabomination::catalog;
use crabomination::game::types::TurnStep;

use super::judge_kit::*;

/// Domain counts the lands of the player whose upkeep it is.
#[test]
fn collapsing_borders() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::collapsing_borders());
    for d in [catalog::forest, catalog::island, catalog::swamp, catalog::mountain, catalog::plains] {
        ready(&mut g, 1, d());
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.players[1].life, 22);
}

/// CR 602.2b: an ability without the word "target" has none, whatever the seat sent along.
#[test]
fn cr_602_2b_an_untargeted_ability_takes_no_target() {
    let mut g = pod(2);
    let (drake, ghost) = (ready(&mut g, 0, catalog::shivan_dragon()), ready(&mut g, 1, catalog::skulking_ghost()));
    assert!(activate(&mut g, drake, 0, &[perm(ghost)]));
    assert!(on_board(&g, ghost), "nothing aimed at it");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate_by(&mut g, 0, drake, 0, &[perm(bear)]));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, drake).0, 7, "nothing to fizzle over");
}

/// A headless seat's gift goes where it does something, and so does its harm.
#[test]
fn an_aim_that_would_do_nothing_ranks_last() {
    let mut g = pod(2);
    let (angel, bear) = (ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 0, catalog::grizzly_bears()));
    enters(&mut g, 0, catalog::gale_swooper());
    assert!(flying(&g, bear), "the Angel flies already");
    let (fists, wurm) = (ready(&mut g, 1, catalog::darksteel_colossus()), ready(&mut g, 1, catalog::craw_wurm()));
    enters(&mut g, 0, catalog::ravenous_chupacabra());
    assert!(!on_board(&g, wurm) && on_board(&g, fists) && on_board(&g, angel));
}

/// Three seats: the next opponent's creature before an indestructible one.
#[test]
fn a_kill_goes_past_the_indestructible_to_another_opponent() {
    let mut g = pod(3);
    let (rock, bear) = (ready(&mut g, 1, catalog::darksteel_colossus()), ready(&mut g, 2, catalog::grizzly_bears()));
    g.players[1].life = 5;
    enters(&mut g, 0, catalog::ravenous_chupacabra());
    assert!(!on_board(&g, bear) && on_board(&g, rock));
}
