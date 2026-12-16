//! Regressions found by the audit-build pod sweeps (`scripts/pod_sweep.py`,
//! the hundred-twenty-fifth Commander run onward): each names its seed.

use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

/// CR 704.5d — a token sacrificed to Demonmail Hauberk's "Equip—Sacrifice a
/// creature" ceases to exist at the sweep the activation's priority brings
/// (CR 117.5), not whenever a later action happens to sweep. Audit pod seed
/// 3179098: the cost's events were dispatched but not returned, so the
/// action's gated sweep saw only inert events.
#[test]
fn cr_704_5d_a_token_sacrificed_to_an_equip_cost_ceases_to_exist() {
    let mut g = main_phase();
    let hauberk = g.add_card_to_battlefield(0, catalog::demonmail_hauberk());
    let host = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let tok = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(tok).unwrap().is_token = true;
    g.perform_action(GameAction::Equip { equipment: hauberk, target: host }).expect("equips");
    assert!(g.battlefield_find(tok).is_none(), "the token paid");
    assert!(g.players[0].graveyard.iter().all(|c| !c.is_token), "the token is gone before anyone acts");
}
