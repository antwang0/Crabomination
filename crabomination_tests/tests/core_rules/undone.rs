//! The two-hundred-thirty-eighth run: what `meta_sweep`'s done-and-undone
//! relations found.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;

fn exile(g: &mut GameState, id: CardId) {
    let e = g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &EffectContext::for_spell(0, perm(id), 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&e);
    g.check_state_based_actions();
}

/// CR 613.6 — of two Titania's Songs the first makes creatures of the artifacts, and does all it says to them; one gone, its
/// effect lasts the turn, and the other's is the same.
#[test]
fn cr_613_6_two_songs_and_one_of_them_gone() {
    let mut g = game(2);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let songs = [0, 1].map(|p| g.add_card_to_battlefield(p, catalog::titanias_song()));
    assert_eq!(pt(&g, ring), (1, 1));
    exile(&mut g, songs[1]);
    assert_eq!(pt(&g, ring), (1, 1));
    exile(&mut g, songs[0]);
    assert_eq!(pt(&g, ring), (1, 1));
    assert!(!has(&g, ring, &Keyword::Flying));
    main_of(&mut g, 1);
    assert_eq!(pt(&g, ring), (0, 0));
}
