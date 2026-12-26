//! INCOMPLETE_CARDS' open rows, closed: each a ruling or a printed clause nothing kept.

use crabomination::catalog;
use crabomination::game::types::TurnStep;

use super::judge_kit::*;

/// Sleep: "during that player's next untap step", whoever has the creature by then.
#[test]
fn sleep_waits_for_that_player() {
    let mut g = pod(3);
    let ids = [ready(&mut g, 2, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    cast(&mut g, catalog::sleep(), &[crabomination::game::types::Target::Player(2)]);
    assert!(tapped(&g, ids[0]) && tapped(&g, ids[1]));
    // Stolen: seat 1's untap step comes first, and isn't the one Sleep names.
    g.battlefield_find_mut(ids[0]).unwrap().controller = 1;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, ids[0]));
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(tapped(&g, ids[1]));
}

/// Green Sun's Twilight at X = 5: "onto the battlefield or into your hand".
#[test]
fn green_suns_twilight_may_keep_them_in_hand() {
    assert!(format!("{:?}", catalog::green_suns_twilight().effect).contains("may_keep_in_hand: true"));
}
