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

/// CR 613.7e / 704.5m — the Sword's new timestamp outranks Frozen in Ice's
/// "loses all abilities", so its protection from blue sheds the Aura at the
/// equip's own sweep, not a later one. Audit pod seeds 3181954, 3183964.
#[test]
fn cr_704_5m_an_aura_falls_off_when_an_equip_grants_protection_from_it() {
    let mut g = main_phase();
    let host = g.add_card_to_battlefield(0, catalog::anti_venom_horrifying_healer());
    let sword = g.add_card_to_battlefield(0, catalog::sword_of_fire_and_ice());
    let ice = g.add_card_to_battlefield(1, catalog::frozen_in_ice());
    g.battlefield_find_mut(ice).unwrap().attached_to = Some(host);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Equip { equipment: sword, target: host }).expect("equips");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, Some(host));
    assert!(g.battlefield_find(ice).is_none(), "the blue Aura is put into its owner's graveyard");
}
